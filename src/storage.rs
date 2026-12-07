//! Password-protected storage: the whole database is serialised to JSON and
//! sealed with XChaCha20-Poly1305 using a key derived by Argon2id.
//!
//! File layout (all integers little-endian):
//! `"SVTR" | version u8 | m_cost u32 | t_cost u32 | p_cost u32 | salt [16] | v2 only: flags u8 | key file id [32] | nonce [24] | ciphertext`
//! Version 2 is written only when a key file is in use (flags bit 0): 32
//! random bytes kept on each computer and passed to Argon2id as its secret, so
//! the key depends on both the password and the key file. Password-only files
//! stay version 1, which older versions of the app can still open.
//! The header is authenticated as associated data, so any tampering is detected.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result, anyhow, bail};
use argon2::{Algorithm, Argon2, Params, Version};
use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rand::RngCore;
use rand::rngs::OsRng;
use zeroize::Zeroizing;

use crate::model::Database;

const MAGIC: &[u8; 4] = b"SVTR";
const V1: u8 = 1;
const V2: u8 = 2;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 24;
const ID_LEN: usize = 32;
const V1_HEADER_LEN: usize = 4 + 1 + 12 + SALT_LEN;
const V2_HEADER_LEN: usize = V1_HEADER_LEN + 1 + ID_LEN;
const FLAG_KEY_FILE: u8 = 1;
/// How many versions of the file a session remembers having had.
const SEEN_VERSIONS: usize = 256;
const KEY_FILE_LEN: usize = 32;
const KEY_ID_LABEL: &[u8] = b"Supervisor key file id v1";

/// Shortest password accepted for a new file or a password change.
pub const MIN_PASSWORD_LEN: usize = 12;

type Blake2b256 = Blake2b<U32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_cost_kib: 64 * 1024,
            t_cost: 3,
            p_cost: 1,
        }
    }
}

impl KdfParams {
    /// Settings read from a file must be sane before Argon2 runs, or a crafted
    /// file could make unlocking allocate terabytes or run for days.
    fn check(self) -> Result<()> {
        if (8 * 1024..=1024 * 1024).contains(&self.m_cost_kib)
            && (1..=10).contains(&self.t_cost)
            && (1..=4).contains(&self.p_cost)
        {
            Ok(())
        } else {
            bail!("the data file asks for unusual key-derivation settings, so it was not opened (it may be damaged)")
        }
    }

    /// Re-keying never keeps settings weaker than the defaults.
    fn at_least_default(self) -> Self {
        let d = Self::default();
        Self {
            m_cost_kib: self.m_cost_kib.max(d.m_cost_kib),
            t_cost: self.t_cost.max(d.t_cost),
            p_cost: self.p_cost.max(d.p_cost),
        }
    }
}

/// Failures the UI handles specially; anything else is shown as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VaultError {
    WrongPassword,
    KeyFileMissing,
    WrongKeyFile,
    InUse,
    ChangedOnDisk,
}

impl std::fmt::Display for VaultError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::WrongPassword => "Incorrect password (or the data file is damaged).",
            Self::KeyFileMissing => "This data file also needs its key file, which isn't on this computer.",
            Self::WrongKeyFile => "This key file belongs to a different data file.",
            Self::InUse => "This data file is already open in another Supervisor window.",
            Self::ChangedOnDisk => "The data file was changed somewhere else since it was unlocked.",
        })
    }
}

impl std::error::Error for VaultError {}

/// The [`VaultError`] behind `err`, if it is one.
pub fn vault_error(err: &anyhow::Error) -> Option<VaultError> {
    err.downcast_ref().copied()
}

/// The optional second factor: 32 random bytes kept on each computer, never
/// next to the data file.
#[derive(Clone)]
pub struct KeyFile(Zeroizing<[u8; KEY_FILE_LEN]>);

impl KeyFile {
    pub fn generate() -> Self {
        let mut bytes = Zeroizing::new([0u8; KEY_FILE_LEN]);
        OsRng.fill_bytes(&mut bytes[..]);
        Self(bytes)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let bytes = Zeroizing::new(fs::read(path).with_context(|| format!("reading {}", path.display()))?);
        if bytes.len() != KEY_FILE_LEN {
            bail!("{} is not a Supervisor key file", path.display());
        }
        let mut key = Zeroizing::new([0u8; KEY_FILE_LEN]);
        key.copy_from_slice(&bytes);
        Ok(Self(key))
    }

    fn write(&self, path: &Path) -> Result<()> {
        write_atomic(path, &self.0[..]).with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }

    /// Stored in the header so a wrong key file is reported before Argon2
    /// runs. It reveals nothing, since the key file is random.
    pub fn id(&self) -> [u8; ID_LEN] {
        let mut h = Blake2b256::new();
        h.update(KEY_ID_LABEL);
        h.update(&self.0[..]);
        h.finalize().into()
    }
}

/// An unlocked data file. Holds the derived key in memory; it is wiped on drop.
pub struct Vault {
    path: PathBuf,
    seal: Seal,
    /// The file as last read or written, to notice other writers.
    on_disk: Option<OnDisk>,
    /// Every version of the file read or written this session (hashes),
    /// newest last. A sync service may put one of them back; see [`Written::restored`].
    seen: Vec<[u8; 32]>,
    /// The `.bak` was written this session, so it holds the file as it was
    /// when unlocked; later saves leave it alone.
    backed_up: bool,
    /// Also keep a copy in a folder of the user's choice.
    copy: Option<BackupCopy>,
    /// Held while unlocked so a second window can't open the same file.
    _lock: Option<fs::File>,
}

/// A copy of the data file in a folder of the user's choice (another drive, a
/// USB stick), replaced on every save. It is the sealed bytes, written from
/// memory, so it is as encrypted as the data file and damage to that file on
/// disk can't reach it. A problem with it never stops the data file saving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupCopy {
    pub file: PathBuf,
    /// When it was last written, if it is there.
    pub saved: Option<SystemTime>,
    /// Why the last attempt failed, or the folder couldn't be reached on unlocking.
    pub problem: Option<String>,
}

impl BackupCopy {
    /// The copy in `folder` of the data file at `data`. The name holds a code
    /// for the data file, so that two called `data.svt` don't replace each
    /// other's copy in one folder.
    fn new(data: &Path, folder: &Path) -> Self {
        let stem = data.file_stem().unwrap_or_default().to_string_lossy();
        Self {
            file: folder.join(format!("{stem}-backup-{}.svt", &path_code(data)[..8])),
            saved: None,
            problem: None,
        }
    }

    /// The copy of the data file at `data` this computer was asked to keep, as it is now.
    fn remembered(data: &Path) -> Option<Self> {
        let folder = backup_folder(data)?;
        let folder = folder.as_path();
        let mut copy = Self::new(data, folder);
        if folder.is_dir() {
            copy.saved = fs::metadata(&copy.file).and_then(|m| m.modified()).ok();
        } else {
            copy.problem = Some(FOLDER_MISSING.into());
        }
        Some(copy)
    }

    fn note(&mut self, written: Result<SystemTime, String>) {
        match written {
            Ok(time) => {
                self.saved = Some(time);
                self.problem = None;
            }
            Err(problem) => self.problem = Some(problem),
        }
    }
}

const FOLDER_MISSING: &str = "The folder isn't available. If it's on a USB stick or network drive, check that it's connected.";

/// Write the copy. The folder is not created if missing: with a USB stick
/// unplugged, that would quietly put the copy on this computer instead.
fn write_copy(file: &Path, bytes: &[u8]) -> Result<SystemTime, String> {
    if file.parent().is_none_or(|folder| !folder.is_dir()) {
        return Err(FOLDER_MISSING.into());
    }
    match write_atomic(file, bytes) {
        Ok(meta) => Ok(meta.modified().unwrap_or_else(|_| SystemTime::now())),
        Err(e) => Err(e.to_string()),
    }
}

/// What the data file was when last read or written. Its length and
/// modified time are checked first; the file is read and hashed only when
/// they differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnDisk {
    hash: [u8; 32],
    len: u64,
    modified: Option<SystemTime>,
}

impl OnDisk {
    /// `meta` should be read before `bytes`, so a change in between makes
    /// them disagree and the next save reads the file again.
    fn of(bytes: &[u8], meta: &fs::Metadata) -> Self {
        Self {
            hash: hash(bytes),
            len: meta.len(),
            modified: meta.modified().ok(),
        }
    }

    fn same_size_and_time(&self, meta: &fs::Metadata) -> bool {
        self.modified.is_some() && self.len == meta.len() && self.modified == meta.modified().ok()
    }
}

/// Everything re-keying replaces. A new one is saved with before it's swapped
/// in, so a failed save leaves the old password and key file working.
struct Seal {
    params: KdfParams,
    salt: [u8; SALT_LEN],
    key: Zeroizing<[u8; 32]>,
    key_file: Option<KeyFile>,
}

impl Seal {
    fn new(password: &str, key_file: Option<KeyFile>, params: KdfParams) -> Result<Self> {
        let mut salt = [0u8; SALT_LEN];
        OsRng.fill_bytes(&mut salt);
        let key = derive_key(password, &salt, params, key_file.as_ref())?;
        Ok(Self {
            params,
            salt,
            key,
            key_file,
        })
    }

    fn header(&self) -> Header {
        Header {
            params: self.params,
            salt: self.salt,
            key_id: self.key_file.as_ref().map(KeyFile::id),
        }
    }
}

struct Header {
    params: KdfParams,
    salt: [u8; SALT_LEN],
    key_id: Option<[u8; ID_LEN]>,
}

impl Header {
    /// Parses and sanity-checks the header; also returns its length.
    fn parse(bytes: &[u8], path: &Path) -> Result<(Self, usize)> {
        let not_ours = || anyhow!("{} is not a Supervisor data file", path.display());
        if bytes.len() < V1_HEADER_LEN + NONCE_LEN || &bytes[..4] != MAGIC {
            return Err(not_ours());
        }
        let len = match bytes[4] {
            V1 => V1_HEADER_LEN,
            V2 => V2_HEADER_LEN,
            v => bail!("unsupported data file version {v} – it may need a newer Supervisor"),
        };
        if bytes.len() < len + NONCE_LEN {
            return Err(not_ours());
        }
        let params = KdfParams {
            m_cost_kib: read_u32(bytes, 5),
            t_cost: read_u32(bytes, 9),
            p_cost: read_u32(bytes, 13),
        };
        params.check()?;
        let salt = bytes[17..V1_HEADER_LEN].try_into().expect("salt");
        let mut key_id = None;
        if len == V2_HEADER_LEN {
            let flags = bytes[V1_HEADER_LEN];
            if flags & !FLAG_KEY_FILE != 0 {
                bail!("this data file needs a newer Supervisor");
            }
            if flags & FLAG_KEY_FILE != 0 {
                key_id = Some(bytes[V1_HEADER_LEN + 1..V2_HEADER_LEN].try_into().expect("id"));
            }
        }
        Ok((Self { params, salt, key_id }, len))
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut h = Vec::with_capacity(V2_HEADER_LEN);
        h.extend_from_slice(MAGIC);
        h.push(if self.key_id.is_some() { V2 } else { V1 });
        h.extend_from_slice(&self.params.m_cost_kib.to_le_bytes());
        h.extend_from_slice(&self.params.t_cost.to_le_bytes());
        h.extend_from_slice(&self.params.p_cost.to_le_bytes());
        h.extend_from_slice(&self.salt);
        if let Some(id) = &self.key_id {
            h.push(FLAG_KEY_FILE);
            h.extend_from_slice(id);
        }
        h
    }
}

fn project_dirs() -> Option<directories::ProjectDirs> {
    directories::ProjectDirs::from("", "", "Supervisor")
}

pub fn default_path() -> PathBuf {
    project_dirs()
        .map(|d| d.data_dir().join("data.svt"))
        .unwrap_or_else(|| PathBuf::from("supervisor-data.svt"))
}

/// Where this computer keeps its key file: `~/.config/supervisor` on Linux,
/// `%APPDATA%\Supervisor\config` on Windows and `~/Library/Preferences/Supervisor`
/// on macOS (not Application Support, where the data file lives by default).
pub fn key_file_path() -> Option<PathBuf> {
    project_dirs().map(|d| d.preference_dir().join("key.bin"))
}

fn derive_key(
    password: &str,
    salt: &[u8],
    params: KdfParams,
    key_file: Option<&KeyFile>,
) -> Result<Zeroizing<[u8; 32]>> {
    params.check()?;
    let p = Params::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(32))
        .map_err(|e| anyhow!("invalid key-derivation parameters: {e}"))?;
    let argon2 = match key_file {
        Some(k) => Argon2::new_with_secret(&k.0[..], Algorithm::Argon2id, Version::V0x13, p)
            .map_err(|e| anyhow!("key derivation failed: {e}"))?,
        None => Argon2::new(Algorithm::Argon2id, Version::V0x13, p),
    };
    let mut key = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(password.as_bytes(), salt, key.as_mut())
        .map_err(|e| anyhow!("key derivation failed: {e}"))?;
    Ok(key)
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"))
}

fn decrypt(bytes: &[u8], path: &Path, password: &str, key_file: Option<&KeyFile>) -> Result<(Seal, Database)> {
    let (header, len) = Header::parse(bytes, path)?;
    let key_file = match header.key_id {
        None => None,
        Some(id) => {
            let k = key_file.ok_or(VaultError::KeyFileMissing)?;
            if k.id() != id {
                return Err(VaultError::WrongKeyFile.into());
            }
            Some(k.clone())
        }
    };
    let key = derive_key(password, &header.salt, header.params, key_file.as_ref())?;
    let cipher = XChaCha20Poly1305::new(key.as_ref().into());
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                XNonce::from_slice(&bytes[len..len + NONCE_LEN]),
                Payload {
                    msg: &bytes[len + NONCE_LEN..],
                    aad: &bytes[..len],
                },
            )
            .map_err(|_| VaultError::WrongPassword)?,
    );
    let mut db: Database = serde_json::from_slice(&plaintext).context("decrypted data could not be read")?;
    db.upgrade();
    let seal = Seal {
        params: header.params,
        salt: header.salt,
        key,
        key_file,
    };
    Ok((seal, db))
}

impl Vault {
    /// Create a new data file at `path`, protected by `password`.
    pub fn create(path: &Path, password: &str, db: &Database) -> Result<Self> {
        Self::create_with_params(path, password, db, KdfParams::default())
    }

    fn create_with_params(path: &Path, password: &str, db: &Database, params: KdfParams) -> Result<Self> {
        let mut vault = Self {
            _lock: lock_file(path)?,
            path: path.to_path_buf(),
            seal: Seal::new(password, None, params)?,
            on_disk: None,
            seen: Vec::new(),
            backed_up: false,
            copy: None,
        };
        // Refuses if a file appeared there in the meantime.
        vault.save(db)?;
        Ok(vault)
    }

    /// Decrypt an existing data file. `key_file` is used only if the file
    /// asks for one.
    pub fn open(path: &Path, password: &str, key_file: Option<&KeyFile>) -> Result<(Self, Database)> {
        let lock = lock_file(path)?;
        let read = || -> io::Result<_> { Ok((fs::metadata(path)?, fs::read(path)?)) };
        let (meta, bytes) = read().with_context(|| format!("reading {}", path.display()))?;
        let (seal, db) = decrypt(&bytes, path, password, key_file)?;
        let vault = Self {
            path: path.to_path_buf(),
            seal,
            on_disk: Some(OnDisk::of(&bytes, &meta)),
            seen: vec![hash(&bytes)],
            backed_up: false,
            copy: BackupCopy::remembered(path),
            _lock: lock,
        };
        Ok((vault, db))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn uses_key_file(&self) -> bool {
        self.seal.key_file.is_some()
    }

    /// Encrypt and write atomically. The first save of a session keeps the
    /// file as it was as `<name>.bak`. Fails with [`VaultError::ChangedOnDisk`]
    /// rather than overwrite a file that another window or computer has
    /// written since.
    pub fn save(&mut self, db: &Database) -> Result<()> {
        let bytes = self.seal(db)?;
        let written = self.writer().write(&bytes)?;
        self.saved(written);
        Ok(())
    }

    /// Save even though the file changed elsewhere; that version becomes the `.bak`.
    pub fn overwrite(&mut self, db: &Database) -> Result<()> {
        let bytes = self.seal(db)?;
        let written = self.writer().put(&bytes, false, true)?;
        self.saved(written);
        Ok(())
    }

    /// The first half of a save: `db` serialised and encrypted. The second
    /// half, [`Writer::write`], only needs these bytes.
    pub fn seal(&self, db: &Database) -> Result<Vec<u8>> {
        sealed(&self.seal, db)
    }

    /// The disk half of a save, to run on another thread if need be.
    pub fn writer(&self) -> Writer {
        Writer {
            path: self.path.clone(),
            on_disk: self.on_disk,
            seen: self.seen.clone(),
            backup: !self.backed_up,
            copy: self.copy.as_ref().map(|c| c.file.clone()),
        }
    }

    pub fn backup_copy(&self) -> Option<&BackupCopy> {
        self.copy.as_ref()
    }

    /// Keep a copy in `folder` from now on (written straight away, so a
    /// folder that doesn't work is found out now), or with `None`, stop. A
    /// copy already written stays where it is. Remembered on this computer
    /// only: a folder here may mean nothing on another computer sharing the file.
    pub fn set_backup_folder(&mut self, folder: Option<&Path>, db: &Database) -> Result<()> {
        let Some(folder) = folder else {
            remember_backup_folder(&self.path, None)?;
            self.copy = None;
            return Ok(());
        };
        let mut copy = BackupCopy::new(&self.path, folder);
        if same_folder(&copy.file, &self.path) {
            bail!("Choose another folder: this is where the data file is, so a problem there would take both.");
        }
        if key_file_path().is_some_and(|k| same_folder(&copy.file, &k)) {
            bail!("Choose another folder: a copy next to the key file would let anyone with that folder open it with just the password.");
        }
        let written = write_copy(&copy.file, &self.seal(db)?).map_err(|e| anyhow!(e))?;
        copy.note(Ok(written));
        remember_backup_folder(&self.path, Some(folder)).context("remembering the backup folder")?;
        self.copy = Some(copy);
        Ok(())
    }

    /// Write the copy now, with the data as it is. The result is also in [`Vault::backup_copy`].
    pub fn backup_now(&mut self, db: &Database) -> Result<()> {
        let bytes = self.seal(db)?;
        let Some(copy) = &mut self.copy else { return Ok(()) };
        let written = write_copy(&copy.file, &bytes);
        copy.note(written.clone());
        written.map(|_| ()).map_err(|e| anyhow!(e))
    }

    /// Make the file as it is now the next `.bak`: the next save backs it
    /// up first, as the first save after unlocking does.
    pub fn mark_restore_point(&mut self) {
        self.backed_up = false;
    }

    /// Record a save finished by a [`Writer`].
    pub fn saved(&mut self, written: Written) {
        self.note_written(written.on_disk);
        self.backed_up |= written.backed_up;
        self.note_copy(written.copied);
    }

    fn note_written(&mut self, on_disk: OnDisk) {
        self.on_disk = Some(on_disk);
        self.seen.retain(|h| *h != on_disk.hash);
        self.seen.push(on_disk.hash);
        if self.seen.len() > SEEN_VERSIONS {
            self.seen.remove(0);
        }
    }

    fn note_copy(&mut self, written: Option<Result<SystemTime, String>>) {
        if let (Some(copy), Some(written)) = (&mut self.copy, written) {
            copy.note(written);
        }
    }

    /// Whether `password` is the one the file is sealed with (no disk access).
    #[cfg(test)]
    pub fn check_password(&self, password: &str) -> Result<bool> {
        self.password_check().matches(password)
    }

    /// What checking a password needs, to do it on another thread: key
    /// derivation is slow on purpose, and would freeze the window.
    pub fn password_check(&self) -> PasswordCheck {
        PasswordCheck {
            params: self.seal.params,
            salt: self.seal.salt,
            key: self.seal.key.clone(),
            key_file: self.seal.key_file.clone(),
        }
    }

    /// Re-key the file with a new password (fresh salt) and save immediately.
    #[cfg(test)]
    pub fn change_password(&mut self, current: &str, new: &str, db: &Database) -> Result<()> {
        let job = self.change_password_job(Zeroizing::new(current.into()), Zeroizing::new(new.into()));
        self.rekey(job()?, db)
    }

    /// Re-key the file to need `key_file` as well as the password, or (with
    /// `None`) the password alone.
    #[cfg(test)]
    pub fn set_key_file(&mut self, password: &str, key_file: Option<KeyFile>, db: &Database) -> Result<()> {
        let job = self.set_key_file_job(Zeroizing::new(password.into()), key_file);
        self.rekey(job()?, db)
    }

    /// The slow part of [`Vault::change_password`], to run on any thread;
    /// [`Vault::rekey`] then saves with its result.
    pub fn change_password_job(&self, current: Zeroizing<String>, new: Zeroizing<String>) -> impl FnOnce() -> Result<NewSeal> + Send + 'static {
        self.rekey_job(current, new, self.seal.key_file.clone())
    }

    /// The slow part of [`Vault::set_key_file`], to run on any thread;
    /// [`Vault::rekey`] then saves with its result.
    pub fn set_key_file_job(&self, password: Zeroizing<String>, key_file: Option<KeyFile>) -> impl FnOnce() -> Result<NewSeal> + Send + 'static {
        self.rekey_job(password.clone(), password, key_file)
    }

    /// Checks `current` and derives the key for `password` and `key_file`.
    fn rekey_job(
        &self,
        current: Zeroizing<String>,
        password: Zeroizing<String>,
        key_file: Option<KeyFile>,
    ) -> impl FnOnce() -> Result<NewSeal> + Send + 'static {
        let check = self.password_check();
        let params = self.seal.params.at_least_default();
        move || {
            // A typo here would otherwise become the new password.
            if !check.matches(&current)? {
                return Err(VaultError::WrongPassword.into());
            }
            Ok(NewSeal(Seal::new(&password, key_file, params)?))
        }
    }

    /// The quick part of a re-key: save `db` sealed the new way, then keep
    /// that seal. A failed save leaves the old password and key file working.
    pub fn rekey(&mut self, next: NewSeal, db: &Database) -> Result<()> {
        let NewSeal(next) = next;
        let bytes = sealed(&next, db)?;
        // The copy is re-sealed here too, so the old password stops opening it.
        let written = self.writer().put(&bytes, true, false)?;
        self.note_written(written.on_disk);
        self.note_copy(written.copied);
        self.seal = next;
        // The backup is still sealed the old way; don't leave it behind. The
        // next save backs up the file as it is now.
        let _ = fs::remove_file(sibling(&self.path, "bak"));
        self.backed_up = false;
        Ok(())
    }
}

/// What checking a password against an unlocked file needs; see
/// [`Vault::password_check`].
#[derive(Clone)]
pub struct PasswordCheck {
    params: KdfParams,
    salt: [u8; SALT_LEN],
    key: Zeroizing<[u8; 32]>,
    key_file: Option<KeyFile>,
}

impl PasswordCheck {
    /// Whether `password` is the one the file is sealed with.
    pub fn matches(&self, password: &str) -> Result<bool> {
        let key = derive_key(password, &self.salt, self.params, self.key_file.as_ref())?;
        Ok(key.iter().zip(self.key.iter()).fold(0, |acc, (a, b)| acc | (a ^ b)) == 0)
    }
}

/// A new password or key file, its key derived and ready for [`Vault::rekey`].
pub struct NewSeal(Seal);

/// Serialise and encrypt `db` into the bytes of a data file.
fn sealed(seal: &Seal, db: &Database) -> Result<Vec<u8>> {
    let plaintext = Zeroizing::new(serde_json::to_vec(db)?);
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let header = seal.header().to_bytes();
    let cipher = XChaCha20Poly1305::new(seal.key.as_ref().into());
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &plaintext,
                aad: &header,
            },
        )
        .map_err(|_| anyhow!("encryption failed"))?;
    let mut bytes = Vec::with_capacity(header.len() + NONCE_LEN + ciphertext.len());
    bytes.extend_from_slice(&header);
    bytes.extend_from_slice(&nonce);
    bytes.extend_from_slice(&ciphertext);
    Ok(bytes)
}

/// Writes sealed bytes to a vault's file. It holds no key and only ever
/// sees ciphertext, so saving can run off the UI thread.
pub struct Writer {
    path: PathBuf,
    on_disk: Option<OnDisk>,
    /// Versions of the file this session already has: finding one of them
    /// on disk is no one else's work.
    seen: Vec<[u8; 32]>,
    /// Keep the file as it is now as the `.bak` first.
    backup: bool,
    /// Also write the same bytes here, once the data file is safely written.
    copy: Option<PathBuf>,
}

/// A finished [`Writer::write`], for [`Vault::saved`].
pub struct Written {
    on_disk: OnDisk,
    backed_up: bool,
    /// The file on disk had gone back to an earlier version from this
    /// session (a sync service restoring it), and was saved over.
    pub restored: bool,
    /// How writing the copy went, if there is one.
    copied: Option<Result<SystemTime, String>>,
}

impl Writer {
    /// Write `bytes` atomically, first keeping the file as `<name>.bak` if
    /// this is the session's first save. Fails with
    /// [`VaultError::ChangedOnDisk`] rather than overwrite a file that
    /// another window or computer has written since.
    pub fn write(&self, bytes: &[u8]) -> Result<Written> {
        self.put(bytes, true, self.backup)
    }

    fn put(&self, bytes: &[u8], check: bool, backup: bool) -> Result<Written> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            create_private_dir(dir)?;
        }
        let reading = || format!("reading {}", self.path.display());
        let mut backed_up = false;
        let mut restored = false;
        match fs::metadata(&self.path) {
            Ok(meta) => {
                // Same size and time as last written: unchanged, no need to read it.
                let unchanged = self.on_disk.is_some_and(|d| d.same_size_and_time(&meta));
                if backup || (check && !unchanged) {
                    let old = fs::read(&self.path).with_context(reading)?;
                    let old_hash = hash(&old);
                    if check && Some(old_hash) != self.on_disk.map(|d| d.hash) {
                        // One of this session's own earlier versions, put back by a
                        // sync service (OneDrive, Dropbox…): everything in it is
                        // in this save too, so writing over it loses nothing.
                        if !self.seen.contains(&old_hash) {
                            return Err(VaultError::ChangedOnDisk.into());
                        }
                        restored = true;
                    }
                    if backup {
                        write_atomic(&sibling(&self.path, "bak"), &old).context("writing backup")?;
                        backed_up = true;
                    }
                }
            }
            // Deleted or moved elsewhere: nothing to lose by writing it again.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(reading),
        }
        let meta = write_atomic(&self.path, bytes).context("replacing data file")?;
        Ok(Written {
            on_disk: OnDisk::of(bytes, &meta),
            backed_up,
            restored,
            copied: self.copy.as_deref().map(|file| write_copy(file, bytes)),
        })
    }
}

/// The key file a data file asks for, if any (reads only the header).
pub fn required_key_id(path: &Path) -> Result<Option<[u8; ID_LEN]>> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(Header::parse(&bytes, path)?.0.key_id)
}

/// This computer's key file, if it has one.
pub fn local_key_file() -> Result<Option<KeyFile>> {
    match key_file_path() {
        Some(path) if path.exists() => KeyFile::read(&path).map(Some),
        _ => Ok(None),
    }
}

/// Make `key` this computer's key file.
pub fn install_key_file(key: &KeyFile) -> Result<()> {
    install_key_file_at(key, &key_file_path().context("no folder for settings on this computer")?)
}

/// A different key file already at `dest` is kept beside it as
/// `key-<id>.bin`, in case another data file needs it.
fn install_key_file_at(key: &KeyFile, dest: &Path) -> Result<()> {
    if dest.exists() {
        let existing = KeyFile::read(dest)
            .with_context(|| format!("{} is in the way; move it somewhere else first", dest.display()))?;
        if existing.id() == key.id() {
            return Ok(());
        }
        let aside = dest.with_file_name(format!("key-{}.bin", &hex(&existing.id())[..8]));
        fs::rename(dest, &aside).context("moving the previous key file aside")?;
    }
    if let Some(dir) = dest.parent() {
        create_private_dir(dir)?;
    }
    key.write(dest)
}

/// Copy a key file (e.g. from a backup) into place, if it's the one `expected` names.
pub fn import_key_file(src: &Path, expected: [u8; ID_LEN]) -> Result<KeyFile> {
    let key = KeyFile::read(src)?;
    if key.id() != expected {
        return Err(VaultError::WrongKeyFile.into());
    }
    install_key_file(&key)?;
    Ok(key)
}

/// Save a backup copy of `key` at `dest`, which must not be in the data
/// file's folder (a backup there would travel with the data file) or the
/// folder the key file already lives in.
pub fn save_key_backup(key: &KeyFile, dest: &Path, data_file: &Path) -> Result<()> {
    if same_folder(dest, data_file) {
        bail!("Choose another place: a backup next to the data file would let anyone with the data file open it.");
    }
    if key_file_path().is_some_and(|k| same_folder(dest, &k)) {
        bail!("Choose another place, such as a USB stick: this is where the key file already is.");
    }
    key.write(dest)
}

/// Whether two files are (or would be) in the same folder.
pub fn same_folder(a: &Path, b: &Path) -> bool {
    let folder = |p: &Path| canonical(p.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    folder(a) == folder(b)
}

/// Why `password` is too weak for a new file or a password change, if it is.
pub fn password_problem(password: &str) -> Option<String> {
    const COMMON: &[&str] = &[
        "password", "passw0rd", "qwerty", "letmein", "welcome", "iloveyou", "admin", "monkey",
        "dragon", "football", "sunshine", "princess", "baseball", "superman", "trustno1",
        "supervisor", "university", "ulster", "student", "changeme", "secret", "abc",
    ];
    const RUNS: &[&str] = &[
        "abcdefghijklmnopqrstuvwxyz",
        "01234567890123456789",
        "qwertyuiopasdfghjklzxcvbnm",
    ];
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Some(format!(
            "Use at least {MIN_PASSWORD_LEN} characters – a short sentence you'll remember works well."
        ));
    }
    let lower = password.to_lowercase();
    let core = lower.trim_matches(|c: char| !c.is_alphabetic());
    let mut distinct: Vec<char> = lower.chars().collect();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() < 5
        || COMMON.contains(&core)
        || RUNS.iter().any(|run| run.contains(lower.as_str()) || (!core.is_empty() && run.contains(core)))
    {
        return Some("That password is too easy to guess – try a short sentence instead.".into());
    }
    None
}

/// A fingerprint of the database for spotting edits. The JSON streams straight
/// into the hash, so no plaintext copy is left behind.
pub fn fingerprint(db: &Database) -> [u8; 32] {
    struct Hasher(Blake2b256);
    impl Write for Hasher {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.update(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut h = Hasher(Blake2b256::new());
    serde_json::to_writer(&mut h, db).expect("the database always serialises");
    h.0.finalize().into()
}

fn hash(bytes: &[u8]) -> [u8; 32] {
    Blake2b256::digest(bytes).into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Write `bytes` to `path` through a new owner-only temp file with a random
/// name, then rename it into place: a crash never leaves a half-written file,
/// and a link planted at a fixed temp name can't redirect the write. Returns
/// the new file's metadata, taken before the rename (which keeps it), so
/// another writer replacing the file straight after can't be mistaken for it.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<fs::Metadata> {
    let mut suffix = [0u8; 8];
    OsRng.fill_bytes(&mut suffix);
    let tmp = sibling(path, &format!("{}.tmp", hex(&suffix)));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    let meta = match written
        .and_then(|()| fs::metadata(&tmp))
        .and_then(|meta| fs::rename(&tmp, path).map(|()| meta))
    {
        Ok(meta) => meta,
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    };
    // Make the rename itself survive a crash.
    #[cfg(unix)]
    {
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let _ = fs::File::open(dir).and_then(|d| d.sync_all());
    }
    Ok(meta)
}

/// Create `dir` (and parents) readable only by you. Existing folders are left alone.
fn create_private_dir(dir: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir).with_context(|| format!("creating {}", dir.display()))
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .ok()
        .or_else(|| {
            let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            Some(fs::canonicalize(dir).ok()?.join(path.file_name()?))
        })
        .unwrap_or_else(|| path.to_path_buf())
}

/// A code for the file at `path` on this computer.
fn path_code(path: &Path) -> String {
    hex(&hash(canonical(path).as_os_str().as_encoded_bytes())[..16])
}

/// Take this computer's lock on `path` for as long as the file is unlocked.
/// Lock files live in the app's own folder rather than next to the data file,
/// so nothing extra lands in a synced folder; another computer writing the
/// same file is caught by the changed-on-disk check instead.
fn lock_file(path: &Path) -> Result<Option<fs::File>> {
    // Tests open throwaway files; keep their locks out of the real app folder.
    let dir = if cfg!(test) {
        Some(std::env::temp_dir().join("supervisor-test-locks"))
    } else {
        project_dirs().map(|d| d.data_local_dir().join("locks"))
    };
    let Some(dir) = dir else { return Ok(None) };
    if create_private_dir(&dir).is_err() {
        return Ok(None);
    }
    let name = path_code(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let Ok(file) = options.open(dir.join(format!("{name}.lock"))) else { return Ok(None) };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Err(VaultError::InUse.into()),
        // Filesystems without locking: carry on without it.
        Err(fs::TryLockError::Error(_)) => Ok(None),
    }
}

/// The smallest and largest size of the interface, as a zoom factor.
pub const UI_SCALE: (f32, f32) = (0.6, 2.0);

/// The window on this computer when it was last used: its size in logical
/// pixels when not maximised, and whether it was maximised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

/// The smallest window the interface is laid out for.
pub const MIN_WINDOW: (f32, f32) = (960.0, 600.0);

/// What this computer remembers, in `preferences.toml` in the app's config
/// folder: nothing personal, and nothing another computer sharing the data
/// file should have, as each has its own screen and its own folders. The
/// key file is not here: it is a secret, kept on its own.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
struct Preferences {
    /// The data file opened last.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_file: Option<String>,
    /// "light" or "dark".
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    /// The name of the colour palette.
    #[serde(skip_serializing_if = "Option::is_none")]
    palette: Option<String>,
    /// The size of text and controls, as a zoom factor.
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<WindowPref>,
    /// The folder for a backup copy of each data file, by its full path.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    backup_folders: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct WindowPref {
    width: u32,
    height: u32,
    #[serde(default)]
    maximized: bool,
}

const PREFERENCES_HEADER: &str = "# Supervisor's preferences on this computer. The data file is kept elsewhere;\n\
# this file holds nothing about students and may be deleted to start afresh.\n\n";

/// The files used for the same purpose before 0.12, one per preference.
const OLD_FILES: [&str; 5] = ["last_file.txt", "ui_scale.txt", "mode.txt", "palette.txt", "window.txt"];

/// One change to the file at a time from this program, so that two made
/// together (the window and the palette, say) don't undo each other.
static PREFERENCES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl Preferences {
    /// Read leniently: a value that can't be used, from a typing mistake
    /// say, is left out and the others are kept.
    fn parse(text: &str) -> Self {
        let table: toml::Table = text.parse().unwrap_or_default();
        fn get<T: serde::de::DeserializeOwned>(table: &toml::Table, key: &str) -> Option<T> {
            table.get(key)?.clone().try_into().ok()
        }
        Self {
            last_file: get(&table, "last_file"),
            mode: get(&table, "mode"),
            palette: get(&table, "palette"),
            size: get::<f64>(&table, "size").or_else(|| get::<i64>(&table, "size").map(|n| n as f64)),
            window: get(&table, "window"),
            backup_folders: get(&table, "backup_folders").unwrap_or_default(),
        }
    }

    fn text(&self) -> String {
        format!("{PREFERENCES_HEADER}{}", toml::to_string(self).expect("preferences always serialise"))
    }

    /// From the files of versions before 0.12, in `dir`.
    fn from_old_files(dir: &Path) -> Self {
        let read = |name: &str| {
            let text = fs::read_to_string(dir.join(name)).ok()?;
            Some(text.trim().to_owned()).filter(|t| !t.is_empty())
        };
        let window = read("window.txt").and_then(|text| {
            let mut words = text.split_whitespace();
            let width: f32 = words.next()?.parse().ok()?;
            let height: f32 = words.next()?.parse().ok()?;
            let maximized = words.next() == Some("maximized");
            (width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0)
                .then_some(WindowPref { width: width as u32, height: height as u32, maximized })
        });
        Self {
            last_file: read("last_file.txt"),
            mode: read("mode.txt"),
            palette: read("palette.txt"),
            size: read("ui_scale.txt").and_then(|t| t.parse().ok()),
            window,
            backup_folders: BTreeMap::new(),
        }
    }

    fn last_file(&self) -> Option<PathBuf> {
        self.last_file.as_deref().filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    fn dark_mode(&self) -> Option<bool> {
        match self.mode.as_deref()? {
            "dark" => Some(true),
            "light" => Some(false),
            _ => None,
        }
    }

    fn ui_scale(&self) -> Option<f32> {
        let scale = self.size? as f32;
        scale.is_finite().then(|| scale.clamp(UI_SCALE.0, UI_SCALE.1))
    }

    fn window(&self) -> Option<WindowSize> {
        let w = self.window?;
        Some(WindowSize {
            width: (w.width as f32).clamp(MIN_WINDOW.0, 16384.0),
            height: (w.height as f32).clamp(MIN_WINDOW.1, 16384.0),
            maximized: w.maximized,
        })
    }
}

/// Where this computer's preferences are kept.
fn preferences_file() -> Option<PathBuf> {
    // Tests open throwaway files; keep what they remember out of the real app folder.
    let dir = if cfg!(test) {
        Some(std::env::temp_dir().join("supervisor-test-config"))
    } else {
        project_dirs().map(|d| d.config_dir().to_path_buf())
    };
    Some(dir?.join("preferences.toml"))
}

fn lock_preferences() -> std::sync::MutexGuard<'static, ()> {
    PREFERENCES_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The preferences in `file`. When there is none yet, those of an older
/// version beside it are moved into it.
fn read_preferences(file: &Path) -> Preferences {
    if let Ok(text) = fs::read_to_string(file) {
        return Preferences::parse(&text);
    }
    let Some(dir) = file.parent() else { return Preferences::default() };
    let old = Preferences::from_old_files(dir);
    if old != Preferences::default() && write_preferences(file, &old).is_ok() {
        for name in OLD_FILES {
            let _ = fs::remove_file(dir.join(name));
        }
    }
    old
}

fn write_preferences(file: &Path, prefs: &Preferences) -> Result<()> {
    if let Some(dir) = file.parent() {
        create_private_dir(dir)?;
    }
    write_atomic(file, prefs.text().as_bytes()).context("writing the preferences on this computer")?;
    Ok(())
}

fn preferences() -> Preferences {
    let Some(file) = preferences_file() else { return Preferences::default() };
    let _lock = lock_preferences();
    read_preferences(&file)
}

/// Change one thing in the preferences, keeping the rest as they are in the file.
fn change_preferences(change: impl FnOnce(&mut Preferences)) -> Result<()> {
    let file = preferences_file().context("no folder for settings on this computer")?;
    let _lock = lock_preferences();
    let mut prefs = read_preferences(&file);
    change(&mut prefs);
    write_preferences(&file, &prefs)
}

/// The data file opened last on this computer, if one was.
pub fn last_used_path() -> Option<PathBuf> {
    preferences().last_file()
}

pub fn remember_path(path: &Path) {
    // Tests open throwaway files; don't point the real app at them.
    if cfg!(test) {
        return;
    }
    let path = path.to_string_lossy().into_owned();
    let _ = change_preferences(|p| p.last_file = Some(path));
}

/// The size of the interface chosen on this computer, if one was.
pub fn ui_scale() -> Option<f32> {
    if cfg!(test) {
        return None;
    }
    preferences().ui_scale()
}

pub fn remember_ui_scale(scale: f32) {
    // Tests change the zoom; don't change the real app's.
    if cfg!(test) {
        return;
    }
    // Two decimals, so that the file reads 0.85 rather than 0.8500000238.
    let _ = change_preferences(|p| p.size = Some((f64::from(scale) * 100.0).round() / 100.0));
}

/// Whether dark mode was chosen on this computer, if a mode was.
pub fn dark_mode() -> Option<bool> {
    if cfg!(test) {
        return None;
    }
    preferences().dark_mode()
}

pub fn remember_dark_mode(dark: bool) {
    // Tests change the mode; don't change the real app's.
    if cfg!(test) {
        return;
    }
    let _ = change_preferences(|p| p.mode = Some(if dark { "dark" } else { "light" }.into()));
}

/// The name of the palette chosen on this computer, if one was.
pub fn palette_name() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    preferences().palette
}

pub fn remember_palette(name: &str) {
    // Tests change the palette; don't change the real app's.
    if cfg!(test) {
        return;
    }
    let _ = change_preferences(|p| p.palette = Some(name.into()));
}

/// The window as it was left on this computer, if it has been opened here.
pub fn window_size() -> Option<WindowSize> {
    if cfg!(test) {
        return None;
    }
    preferences().window()
}

pub fn remember_window(window: WindowSize) {
    // Tests run in windows of their own size; don't change the real app's.
    if cfg!(test) {
        return;
    }
    let window = WindowPref {
        width: window.width.max(0.0).round() as u32,
        height: window.height.max(0.0).round() as u32,
        maximized: window.maximized,
    };
    let _ = change_preferences(|p| p.window = Some(window));
}

/// How the preferences name the data file at `data`.
fn backup_key(data: &Path) -> String {
    canonical(data).to_string_lossy().into_owned()
}

/// Before 0.12, the backup folder of each data file was in a file of its own.
fn old_backup_file(prefs: &Path, data: &Path) -> Option<PathBuf> {
    Some(prefs.parent()?.join(format!("backup-{}.txt", path_code(data))))
}

/// The folder this computer was asked to keep a copy of the data file at `data` in.
fn backup_folder(data: &Path) -> Option<PathBuf> {
    let file = preferences_file()?;
    let _lock = lock_preferences();
    let mut prefs = read_preferences(&file);
    if let Some(folder) = prefs.backup_folders.get(&backup_key(data)) {
        return Some(PathBuf::from(folder));
    }
    // Moved into the preferences the first time the data file is opened.
    let old = old_backup_file(&file, data)?;
    let folder = fs::read_to_string(&old).ok()?.trim().to_owned();
    if folder.is_empty() {
        return None;
    }
    prefs.backup_folders.insert(backup_key(data), folder.clone());
    if write_preferences(&file, &prefs).is_ok() {
        let _ = fs::remove_file(&old);
    }
    Some(PathBuf::from(folder))
}

fn remember_backup_folder(data: &Path, folder: Option<&Path>) -> Result<()> {
    let key = backup_key(data);
    change_preferences(|p| match folder {
        Some(folder) => {
            p.backup_folders.insert(key, folder.to_string_lossy().into_owned());
        }
        None => {
            p.backup_folders.remove(&key);
        }
    })?;
    if folder.is_none()
        && let Some(old) = preferences_file().and_then(|f| old_backup_file(&f, data))
        && let Err(e) = fs::remove_file(old)
        && e.kind() != io::ErrorKind::NotFound
    {
        return Err(e).context("forgetting the backup folder");
    }
    Ok(())
}

fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(ext);
    path.with_file_name(name)
}

/// Decrypt without taking the lock, to check what was saved while a vault is open.
#[cfg(test)]
pub fn read_database(path: &Path, password: &str, key_file: Option<&KeyFile>) -> Result<Database> {
    let bytes = fs::read(path)?;
    Ok(decrypt(&bytes, path, password, key_file)?.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Student;

    /// The weakest settings a file may have; keeps the tests quick.
    const FAST: KdfParams = KdfParams {
        m_cost_kib: 8 * 1024,
        t_cost: 1,
        p_cost: 1,
    };

    fn sample() -> Database {
        let mut db = Database::default();
        db.settings.my_email = "someone@ulster.ac.uk".into();
        db.students.push(Student {
            name: "Grace".into(),
            b_number: "B00123456".into(),
            ..Default::default()
        });
        db
    }

    fn error_of<T>(result: Result<T>) -> Option<VaultError> {
        vault_error(&result.err().expect("should fail"))
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let db = sample();
        Vault::create_with_params(&path, "correct horse", &db, FAST).unwrap();
        let (_, back) = Vault::open(&path, "correct horse", None).unwrap();
        assert_eq!(db, back);
        // Plaintext must not appear on disk.
        let raw = fs::read(&path).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"Grace"));
        assert!(
            !raw.windows(7).any(|w| w == b"someone"),
            "own email is encrypted too"
        );
        // Password-only files stay readable by older versions.
        assert_eq!(raw[4], V1);
    }

    #[test]
    fn wrong_password_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        Vault::create_with_params(&path, "right", &sample(), FAST).unwrap();
        let err = Vault::open(&path, "wrong", None).err().unwrap();
        assert_eq!(vault_error(&err), Some(VaultError::WrongPassword));
        assert_eq!(err.to_string(), "Incorrect password (or the data file is damaged).");
    }

    #[test]
    fn tampering_detected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        Vault::create_with_params(&path, "pw", &sample(), FAST).unwrap();
        let mut raw = fs::read(&path).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 1;
        fs::write(&path, raw).unwrap();
        assert!(Vault::open(&path, "pw", None).is_err());
    }

    #[test]
    fn save_keeps_backup_and_change_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let mut db = sample();
        let mut vault = Vault::create_with_params(&path, "old", &db, FAST).unwrap();
        db.students[0].name = "Grace Hopper".into();
        vault.save(&db).unwrap();
        assert!(sibling(&path, "bak").exists());
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "no temp files left behind: {names:?}");

        assert_eq!(error_of(vault.change_password("typo", "new", &db)), Some(VaultError::WrongPassword));
        vault.change_password("old", "new", &db).unwrap();
        assert!(read_database(&path, "old", None).is_err());
        let back = read_database(&path, "new", None).unwrap();
        assert_eq!(back.students[0].name, "Grace Hopper");
        assert!(!sibling(&path, "bak").exists(), "backup under the old password removed");
        drop(vault);
        // Re-keying never keeps weaker-than-default settings.
        let raw = fs::read(&path).unwrap();
        assert_eq!(read_u32(&raw, 5), KdfParams::default().m_cost_kib);
    }

    /// A non-empty folder in place of the data file makes every save fail;
    /// `unblock_saves` puts the file back.
    fn block_saves(path: &Path) {
        fs::rename(path, sibling(path, "aside")).unwrap();
        fs::create_dir_all(path.join("blocker")).unwrap();
    }

    fn unblock_saves(path: &Path) {
        fs::remove_dir_all(path).unwrap();
        fs::rename(sibling(path, "aside"), path).unwrap();
    }

    #[test]
    fn failed_password_change_keeps_old_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let mut db = sample();
        let mut vault = Vault::create_with_params(&path, "old", &db, FAST).unwrap();
        block_saves(&path);
        assert!(vault.change_password("old", "new", &db).is_err());
        // The next autosave, once the disk works again, must still use the old password.
        unblock_saves(&path);
        db.students[0].name = "Changed".into();
        vault.save(&db).unwrap();
        assert!(vault.check_password("old").unwrap());
        assert_eq!(read_database(&path, "old", None).unwrap().students[0].name, "Changed");
        assert!(read_database(&path, "new", None).is_err());
    }

    #[test]
    fn backup_is_the_file_as_unlocked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let bak = sibling(&path, "bak");
        let mut db = sample();
        drop(Vault::create_with_params(&path, "pw", &db, FAST).unwrap());
        let (mut vault, _) = Vault::open(&path, "pw", None).unwrap();
        let as_unlocked = fs::read(&path).unwrap();

        db.students[0].name = "First edit".into();
        vault.save(&db).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), as_unlocked);

        // Later saves leave the backup alone, and don't read the data file:
        // they still work when it can't be read.
        for name in ["Second edit", "Third edit"] {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o200)).unwrap();
            }
            db.students[0].name = name.into();
            vault.save(&db).unwrap();
        }
        assert_eq!(fs::read(&bak).unwrap(), as_unlocked);
        assert_eq!(read_database(&path, "pw", None).unwrap().students[0].name, "Third edit");

        // Rewritten with the same bytes, as a sync client may do: not a conflict.
        fs::write(&path, fs::read(&path).unwrap()).unwrap();
        vault.save(&db).unwrap();

        // Changed elsewhere: still caught, and kept as the backup when replaced.
        fs::write(&path, b"someone else's version").unwrap();
        assert_eq!(error_of(vault.save(&db)), Some(VaultError::ChangedOnDisk));
        vault.overwrite(&db).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), b"someone else's version");
        db.students[0].name = "After".into();
        vault.save(&db).unwrap();
        assert_eq!(fs::read(&bak).unwrap(), b"someone else's version", "still the other version");
    }

    #[test]
    fn crafted_kdf_settings_rejected_before_argon2() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        Vault::create_with_params(&path, "pw", &sample(), FAST).unwrap();
        let good = fs::read(&path).unwrap();
        for (at, value) in [(5, u32::MAX), (5, 16), (9, u32::MAX), (9, 0), (13, 255)] {
            let mut raw = good.clone();
            raw[at..at + 4].copy_from_slice(&u32::to_le_bytes(value));
            fs::write(&path, raw).unwrap();
            let start = std::time::Instant::now();
            let err = Vault::open(&path, "pw", None).err().unwrap();
            assert!(err.to_string().contains("unusual"), "{err}");
            assert!(start.elapsed().as_secs() < 2);
        }
    }

    #[cfg(unix)]
    #[test]
    fn files_are_private_and_links_not_followed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("new-folder");
        let path = folder.join("data.svt");
        let mut vault = Vault::create_with_params(&path, "pw", &sample(), FAST).unwrap();
        // A link planted at the old fixed temp name must not be written through.
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, "keep me").unwrap();
        std::os::unix::fs::symlink(&victim, sibling(&path, "tmp")).unwrap();
        vault.save(&sample()).unwrap();
        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep me");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&sibling(&path, "bak")), 0o600);
    }

    #[test]
    fn second_window_refused_and_outside_changes_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let mut db = sample();
        let mut vault = Vault::create_with_params(&path, "pw", &db, FAST).unwrap();
        assert_eq!(error_of(Vault::open(&path, "pw", None)), Some(VaultError::InUse));

        // Another computer (via a synced folder) writes the file.
        let mut theirs = sample();
        theirs.students[0].name = "Theirs".into();
        let meta = fs::metadata(&path).unwrap();
        let mut other = Vault {
            path: path.clone(),
            seal: Seal::new("pw", None, FAST).unwrap(),
            on_disk: Some(OnDisk::of(&fs::read(&path).unwrap(), &meta)),
            seen: Vec::new(),
            backed_up: true,
            copy: None,
            _lock: None,
        };
        other.save(&theirs).unwrap();

        db.students[0].name = "Mine".into();
        assert_eq!(error_of(vault.save(&db)), Some(VaultError::ChangedOnDisk));
        assert_eq!(read_database(&path, "pw", None).unwrap().students[0].name, "Theirs");
        vault.overwrite(&db).unwrap();
        assert_eq!(read_database(&path, "pw", None).unwrap().students[0].name, "Mine");
        let backup = sibling(&path, "bak");
        assert_eq!(read_database(&backup, "pw", None).unwrap().students[0].name, "Theirs");
        // Back in step: ordinary saves work again.
        vault.save(&db).unwrap();
        drop(vault);
        assert!(Vault::open(&path, "pw", None).is_ok(), "lock released");
    }

    #[test]
    fn an_earlier_version_put_back_by_a_sync_service_is_saved_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let mut db = sample();
        let mut vault = Vault::create_with_params(&path, "pw", &db, FAST).unwrap();
        let first = fs::read(&path).unwrap();
        db.students[0].name = "Second".into();
        vault.save(&db).unwrap();

        // The sync service puts back the version it last uploaded.
        fs::write(&path, &first).unwrap();
        db.students[0].name = "Third".into();
        let bytes = vault.seal(&db).unwrap();
        let written = vault.writer().write(&bytes).unwrap();
        assert!(written.restored);
        vault.saved(written);
        assert_eq!(read_database(&path, "pw", None).unwrap().students[0].name, "Third");

        // Its own versions only: anything else is still someone else's work.
        fs::write(&path, b"another computer's version").unwrap();
        assert_eq!(error_of(vault.save(&db)), Some(VaultError::ChangedOnDisk));
        assert_eq!(fs::read(&path).unwrap(), b"another computer's version");
    }

    #[test]
    fn preferences_are_read_back_and_kept_in_range() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferences.toml");
        assert_eq!(read_preferences(&file), Preferences::default());
        let mut prefs = Preferences {
            last_file: Some("/home/me/data.svt".into()),
            mode: Some("dark".into()),
            palette: Some("Sage".into()),
            size: Some(0.85),
            window: Some(WindowPref { width: 1500, height: 900, maximized: true }),
            backup_folders: BTreeMap::new(),
        };
        prefs.backup_folders.insert("/home/me/data.svt".into(), "/media/usb".into());
        write_preferences(&file, &prefs).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# Supervisor's preferences"), "{text}");
        assert!(text.contains("size = 0.85"), "{text}");
        let back = read_preferences(&file);
        assert_eq!(back, prefs);
        assert_eq!(back.dark_mode(), Some(true));
        assert_eq!(back.ui_scale(), Some(0.85));
        assert_eq!(back.window(), Some(WindowSize { width: 1500.0, height: 900.0, maximized: true }));
        assert_eq!(back.last_file(), Some(PathBuf::from("/home/me/data.svt")));

        let odd = Preferences::parse("size = 9\nmode = \"purple\"\nwindow = { width = 200, height = 100 }\n");
        assert_eq!(odd.ui_scale(), Some(UI_SCALE.1));
        assert_eq!(odd.dark_mode(), None);
        assert_eq!(odd.window(), Some(WindowSize { width: MIN_WINDOW.0, height: MIN_WINDOW.1, maximized: false }));
    }

    #[test]
    fn a_mistake_in_the_preferences_loses_only_that_value() {
        let prefs = Preferences::parse("palette = \"Slate\"\nsize = \"big\"\nmode = \"light\"\n");
        assert_eq!(prefs.palette.as_deref(), Some("Slate"));
        assert_eq!(prefs.ui_scale(), None);
        assert_eq!(prefs.dark_mode(), Some(false));
        assert_eq!(Preferences::parse("not toml at all ["), Preferences::default());
    }

    #[test]
    fn preferences_of_older_versions_are_moved_into_one_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferences.toml");
        fs::write(dir.path().join("last_file.txt"), "/home/me/data.svt\n").unwrap();
        fs::write(dir.path().join("ui_scale.txt"), "1.25").unwrap();
        fs::write(dir.path().join("window.txt"), "1400 880 maximized").unwrap();
        let prefs = read_preferences(&file);
        assert_eq!(prefs.last_file(), Some(PathBuf::from("/home/me/data.svt")));
        assert_eq!(prefs.ui_scale(), Some(1.25));
        assert_eq!(prefs.window(), Some(WindowSize { width: 1400.0, height: 880.0, maximized: true }));
        assert_eq!(prefs.dark_mode(), None);
        assert!(file.exists());
        for name in OLD_FILES {
            assert!(!dir.path().join(name).exists(), "{name} left behind");
        }
        assert_eq!(read_preferences(&file), prefs);
    }

    #[test]
    fn a_backup_folder_from_an_older_version_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let folder = dir.path().join("usb");
        fs::create_dir(&folder).unwrap();
        let db = sample();
        drop(Vault::create_with_params(&path, "pw", &db, FAST).unwrap());
        let old = old_backup_file(&preferences_file().unwrap(), &path).unwrap();
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(&old, folder.to_string_lossy().as_bytes()).unwrap();

        let (vault, _) = Vault::open(&path, "pw", None).unwrap();
        assert_eq!(vault.backup_copy().map(|c| c.file.parent().unwrap().to_path_buf()), Some(folder.clone()));
        assert!(!old.exists());
        drop(vault);
        let (mut vault, _) = Vault::open(&path, "pw", None).unwrap();
        assert!(vault.backup_copy().is_some(), "remembered in the preferences now");
        vault.set_backup_folder(None, &db).unwrap();
    }

    #[test]
    fn key_file_needed_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let db = sample();
        let key = KeyFile::generate();
        let mut vault = Vault::create_with_params(&path, "pw", &db, FAST).unwrap();
        assert_eq!(error_of(vault.set_key_file("typo", Some(key.clone()), &db)), Some(VaultError::WrongPassword));
        vault.set_key_file("pw", Some(key.clone()), &db).unwrap();
        assert!(vault.uses_key_file());
        assert!(vault.check_password("pw").unwrap());
        assert!(!sibling(&path, "bak").exists(), "password-only backup removed");
        drop(vault);

        assert_eq!(fs::read(&path).unwrap()[4], V2);
        assert_eq!(required_key_id(&path).unwrap(), Some(key.id()));
        assert_eq!(error_of(Vault::open(&path, "pw", None)), Some(VaultError::KeyFileMissing));
        let other = KeyFile::generate();
        assert_eq!(error_of(Vault::open(&path, "pw", Some(&other))), Some(VaultError::WrongKeyFile));
        assert_eq!(error_of(Vault::open(&path, "wrong", Some(&key))), Some(VaultError::WrongPassword));

        let (mut vault, back) = Vault::open(&path, "pw", Some(&key)).unwrap();
        assert_eq!(back, db);
        // A password change keeps the key file.
        vault.change_password("pw", "pw2", &db).unwrap();
        assert!(read_database(&path, "pw2", None).is_err());
        assert!(read_database(&path, "pw2", Some(&key)).is_ok());

        vault.set_key_file("pw2", None, &db).unwrap();
        drop(vault);
        assert_eq!(fs::read(&path).unwrap()[4], V1);
        assert_eq!(required_key_id(&path).unwrap(), None);
        assert!(Vault::open(&path, "pw2", None).is_ok());
    }

    #[test]
    fn failed_key_file_change_keeps_old_setup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.svt");
        let db = sample();
        let mut vault = Vault::create_with_params(&path, "pw", &db, FAST).unwrap();
        block_saves(&path);
        assert!(vault.set_key_file("pw", Some(KeyFile::generate()), &db).is_err());
        unblock_saves(&path);
        vault.save(&db).unwrap();
        assert!(!vault.uses_key_file());
        assert!(read_database(&path, "pw", None).is_ok());
    }

    #[test]
    fn key_file_install_import_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let dest = config.join("key.bin");
        let key = KeyFile::generate();
        install_key_file_at(&key, &dest).unwrap();
        assert_eq!(KeyFile::read(&dest).unwrap().id(), key.id());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&dest).unwrap().permissions().mode() & 0o777, 0o600);
        }

        // A different key already installed is kept aside, not overwritten.
        let newer = KeyFile::generate();
        install_key_file_at(&newer, &dest).unwrap();
        assert_eq!(KeyFile::read(&dest).unwrap().id(), newer.id());
        let aside = config.join(format!("key-{}.bin", &hex(&key.id())[..8]));
        assert_eq!(KeyFile::read(&aside).unwrap().id(), key.id());

        fs::write(dir.path().join("short.bin"), [1u8; 5]).unwrap();
        assert!(KeyFile::read(&dir.path().join("short.bin")).is_err());

        let data = dir.path().join("sync").join("data.svt");
        fs::create_dir_all(data.parent().unwrap()).unwrap();
        assert!(save_key_backup(&key, &data.with_file_name("key-backup.bin"), &data).is_err());
        let usb = dir.path().join("usb");
        fs::create_dir_all(&usb).unwrap();
        save_key_backup(&key, &usb.join("key-backup.bin"), &data).unwrap();
        assert_eq!(KeyFile::read(&usb.join("key-backup.bin")).unwrap().id(), key.id());
    }

    /// A vault on a data file in one folder, and another folder for its copy.
    fn vault_and_folder(dir: &tempfile::TempDir) -> (Vault, PathBuf, Database) {
        let data = dir.path().join("data");
        let folder = dir.path().join("usb");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&folder).unwrap();
        let db = sample();
        (Vault::create_with_params(&data.join("data.svt"), "pw", &db, FAST).unwrap(), folder, db)
    }

    fn copy_file(vault: &Vault) -> PathBuf {
        vault.backup_copy().unwrap().file.clone()
    }

    #[test]
    fn backup_copy_follows_every_save_and_is_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, folder, mut db) = vault_and_folder(&dir);
        vault.set_backup_folder(Some(&folder), &db).unwrap();
        let file = copy_file(&vault);
        assert!(file.starts_with(&folder));
        assert_eq!(file.extension().unwrap(), "svt", "the unlock screen can open it");
        // Written straight away, before any save.
        assert_eq!(read_database(&file, "pw", None).unwrap(), db);
        assert!(!fs::read(&file).unwrap().windows(5).any(|w| w == b"Grace"), "encrypted");

        db.students[0].name = "Saved".into();
        vault.save(&db).unwrap();
        assert_eq!(read_database(&file, "pw", None).unwrap().students[0].name, "Saved");
        assert_eq!(fs::read(&file).unwrap(), fs::read(vault.path()).unwrap());
        let names: Vec<_> = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 1, "no temp files or backups of the backup: {names:?}");
        assert!(vault.backup_copy().unwrap().saved.is_some());
        assert_eq!(vault.backup_copy().unwrap().problem, None);

        // Overwriting after a conflict counts as a save too.
        fs::write(vault.path(), b"someone else's version").unwrap();
        db.students[0].name = "Conflict".into();
        assert_eq!(error_of(vault.save(&db)), Some(VaultError::ChangedOnDisk));
        assert_eq!(read_database(&file, "pw", None).unwrap().students[0].name, "Saved", "nothing saved, nothing copied");
        vault.overwrite(&db).unwrap();
        assert_eq!(read_database(&file, "pw", None).unwrap().students[0].name, "Conflict");
    }

    #[test]
    fn data_file_saves_while_the_backup_folder_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, folder, mut db) = vault_and_folder(&dir);
        vault.set_backup_folder(Some(&folder), &db).unwrap();
        let file = copy_file(&vault);
        let unplugged = dir.path().join("unplugged");
        fs::rename(&folder, &unplugged).unwrap();

        db.students[0].name = "While away".into();
        vault.save(&db).unwrap();
        assert_eq!(read_database(vault.path(), "pw", None).unwrap().students[0].name, "While away");
        assert!(vault.backup_copy().unwrap().problem.as_deref().unwrap().contains("isn't available"));
        assert!(!folder.exists(), "the folder isn't made on this computer instead");
        assert!(vault.backup_now(&db).is_err());

        // Back again: the next save puts it right, and reports that it did.
        fs::rename(&unplugged, &folder).unwrap();
        vault.save(&db).unwrap();
        assert_eq!(vault.backup_copy().unwrap().problem, None);
        assert_eq!(read_database(&file, "pw", None).unwrap().students[0].name, "While away");
        // So does asking for it, with nothing new to save.
        fs::remove_file(&file).unwrap();
        vault.backup_now(&db).unwrap();
        assert!(file.exists());
    }

    #[test]
    fn backup_folder_is_checked_and_nothing_changes_if_it_fails() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, folder, db) = vault_and_folder(&dir);
        let beside_the_data = vault.path().parent().unwrap().to_path_buf();
        assert!(vault.set_backup_folder(Some(&beside_the_data), &db).is_err());
        assert!(vault.set_backup_folder(Some(&dir.path().join("no-such-folder")), &db).is_err());
        assert!(vault.backup_copy().is_none());
        assert!(!dir.path().join("no-such-folder").exists());
        vault.set_backup_folder(Some(&folder), &db).unwrap();
        // A failed change keeps the one that works.
        assert!(vault.set_backup_folder(Some(&beside_the_data), &db).is_err());
        assert!(copy_file(&vault).starts_with(&folder));
    }

    #[test]
    fn backup_folder_is_remembered_until_turned_off() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, folder, db) = vault_and_folder(&dir);
        let path = vault.path().to_path_buf();
        vault.set_backup_folder(Some(&folder), &db).unwrap();
        let file = copy_file(&vault);
        drop(vault);

        let (vault, _) = Vault::open(&path, "pw", None).unwrap();
        let copy = vault.backup_copy().unwrap();
        assert_eq!(copy.file, file);
        assert!(copy.saved.is_some(), "says when it was last written");
        assert_eq!(copy.problem, None);
        drop(vault);

        // Noticed on unlocking, before any work is done.
        let unplugged = dir.path().join("unplugged");
        fs::rename(&folder, &unplugged).unwrap();
        let (vault, _) = Vault::open(&path, "pw", None).unwrap();
        assert!(vault.backup_copy().unwrap().problem.is_some());
        drop(vault);
        fs::rename(&unplugged, &folder).unwrap();

        let (mut vault, _) = Vault::open(&path, "pw", None).unwrap();
        vault.set_backup_folder(None, &db).unwrap();
        assert!(vault.backup_copy().is_none());
        assert!(file.exists(), "the copy already there stays");
        vault.set_backup_folder(None, &db).unwrap();
        vault.save(&db).unwrap();
        drop(vault);
        assert!(Vault::open(&path, "pw", None).unwrap().0.backup_copy().is_none());
    }

    #[test]
    fn backup_copy_changes_with_the_password_and_key_file() {
        let dir = tempfile::tempdir().unwrap();
        let (mut vault, folder, db) = vault_and_folder(&dir);
        vault.set_backup_folder(Some(&folder), &db).unwrap();
        let file = copy_file(&vault);
        vault.change_password("pw", "new", &db).unwrap();
        assert!(read_database(&file, "pw", None).is_err(), "the old password no longer opens it");
        assert!(read_database(&file, "new", None).is_ok());

        let key = KeyFile::generate();
        vault.set_key_file("new", Some(key.clone()), &db).unwrap();
        assert!(read_database(&file, "new", None).is_err(), "needs the key file as well");
        assert!(read_database(&file, "new", Some(&key)).is_ok());

        // Not reached: the data file is re-keyed, and the problem is reported.
        let unplugged = dir.path().join("unplugged");
        fs::rename(&folder, &unplugged).unwrap();
        vault.change_password("new", "newer", &db).unwrap();
        assert!(read_database(vault.path(), "newer", Some(&key)).is_ok());
        assert!(vault.backup_copy().unwrap().problem.is_some());
    }

    #[test]
    fn data_files_with_the_same_name_keep_separate_copies() {
        let dir = tempfile::tempdir().unwrap();
        let (mut first, folder, db) = vault_and_folder(&dir);
        let other = dir.path().join("other");
        fs::create_dir_all(&other).unwrap();
        let mut second = Vault::create_with_params(&other.join("data.svt"), "pw2", &db, FAST).unwrap();
        first.set_backup_folder(Some(&folder), &db).unwrap();
        second.set_backup_folder(Some(&folder), &db).unwrap();
        assert_ne!(copy_file(&first), copy_file(&second));
        assert!(read_database(&copy_file(&first), "pw", None).is_ok());
        assert!(read_database(&copy_file(&second), "pw2", None).is_ok());
    }

    #[test]
    fn password_rules() {
        assert!(password_problem("short").is_some());
        assert!(password_problem("12345678901").is_some(), "11 characters");
        for weak in ["password1234", "Password2026!", "123456789012", "aaaaaaaaaaaa", "abcabcabcabc", "qwertyuiop12", "Supervisor2026"] {
            assert!(password_problem(weak).is_some(), "{weak}");
        }
        for fine in ["correct horse battery", "Tea at 4 in MG.201", "my-dog-is-called-Rex"] {
            assert!(password_problem(fine).is_none(), "{fine}");
        }
    }

    #[test]
    fn fingerprint_tracks_changes() {
        let mut db = sample();
        let before = fingerprint(&db);
        assert_eq!(before, fingerprint(&db));
        db.students[0].notes.push('x');
        assert_ne!(before, fingerprint(&db));
    }
}

# Supervisor

Supervisor is a desktop application for the administration of student supervision. It covers final-year projects, research students (PhD and MSc), placement visits and studies advisees. It runs on Linux, Windows and macOS, and it stores all records in a single encrypted file on the user's computer.

## AI Disclosure

The application was developed with Claude Opus 5.5.

![Dashboard](docs/screenshots/dashboard.png)

## User guide

A user guide in PDF, _Supervisor: A Guide for Academic Staff_, describes the application chapter by chapter with annotated figures. It is included in each release zip, and is also available as a separate download, `Supervisor-User-Guide.pdf`, on the [Releases](../../releases) page. Its source is in [`docs/guide`](docs/guide).

## Features

- **Dashboard:** items that require attention, such as unanswered contact, overdue coursework, research deadlines and the end of visas or grants, followed by upcoming events. A research deadline or a student's reminder that is up can be put off with **Later**, for instance until a few weeks before the deadline.
- **Student lists:** one list for each group of students, with the details of the selected student in a side panel. Students can be ticked to copy their emails, ready to paste into the _To_ field of Outlook or Gmail. The sections of the sidebar (Project students, Research, Other, Marking) fold away with a click on their heading, and a folded section still shows the list that is open.
- **Reminders:** anything to remember about a student, in a card under their details: what it is about, its date, and how many days before that date it should appear under _Needs attention_ on the dashboard. It is shown as overdue once the date has passed, until it is ticked as done, and it appears in the calendar on its date.
- **Project supervision:** second markers, coursework deadlines derived from the teaching weeks, and marks from each marker with a suggested agreed mark. Each coursework records who marks it (the supervisor, the second marker, or both) and its weight, from which the module mark is calculated. The poster number is recorded next to the poster. Separate fields apply to SUST students.
- **Research students:** four lists (PhD, PhD External, MSc and MSc External) with assessments, annual reports, submission, viva and reminders. External students have their own list of deadlines.
- **External programmes:** for an external student whose programme has its own stages, academic and professional levels, the grant, standard stages (credits, proficiency, qualifying exam, defence), the defence committee and suggested deadlines. The suggested deadlines follow common practice in Brazil (CAPES, CNPq) and can be changed in Settings › External programmes.
- **Placement visits:** requests, replies, the attendance of the line manager and the mark of each visit. Whether each student is enrolled on the placement module is recorded too, and the dashboard reminds you until it is confirmed. The placement module is added in Settings › Modules & coursework with **Placement** ticked under _Applies to_; until there is one, Supervisor reminds you when it opens. The module also holds the dates by which each visit is to be done and its mark entered, and the dashboard reminds you of them.
- **Marking:** three lists for students whose work is marked but who are not supervised: final-year projects (BEng and MEng, as second marker: poster and dissertation, sorted by poster number), MSc dissertations (as second marker) and placement reports (single marker). Each list shows the progress of the marking and the marks still to be agreed. A student given an extension has their marking date moved on with it. **Poster list (PDF)…** saves a one-page table of the posters to mark (poster number, B number, student, supervisor and course) for the poster session; the PDF is not encrypted.
- **My Teaching:** the modules you teach, each in a card of its own, with their coursework deadlines and exam dates. For each one Supervisor works out when your marks and feedback are due, 20 working days on, and shows how many working days are left, how many scripts are marked and whether they are returned. A list above the cards gives the marking still to do across all modules, the dashboard reminds you as marks fall due, and the calendar shows the deadlines, exams and marking deadlines.
- **Marking deadlines:** marks and feedback are due 20 working days after a coursework's deadline, by the regulations, or on a date given instead; a student's extension moves their date on by as many days. Weekends and the vacations in Settings are left out (a week without lectures is a working week), and a deadline on a weekend counts from the next working day. MSc dissertations and placement reports have their own dates in Settings › Marking deadlines, and a student can have their own. The dashboard reminds you of work you haven't marked from **3 days** before marks are due (adjustable in Settings), and flags it as overdue afterwards: for your own project students once the work is submitted, and for the students you mark without supervising them.
- **Importing students:** project, placement, advisee and marking students can be added from an Excel spreadsheet, such as the list of project allocations, the poster list, the list of placement visits or of advisees. The rows with the user's email or name as supervisor, academic visitor, mentor or second marker are selected, and another can be chosen with **Filter by**.
- **Studies advisees:** contact, replies and meetings for each semester, together with the year of study (1st, 2nd or 4th).
- **Modules:** a card, collapsed by default, for local advisees, project and placement students. For each semester it records whether modules are pending from the previous semester. For each pending module it records the code, the name, the failed component (CW, EX or CW+EX) and the marks. In Semester 2 it also records whether the module was discussed with an advisee. The number of pending modules determines whether the student needs to talk to their advisor, the course director or the Head of School. These thresholds are set in Settings.
- **Reasonable adjustments:** a RAR option for local students, with notes that open only after password confirmation.
- **Meetings:** one-off or repeating, online or in a room, with the status and notes of each week.
- **Student timetables:** the hours in which a student is busy in each semester, with a warning when a meeting clashes.
- **Calendar:** list and month views, with editing, postponing and moving of items, import and export of `.ics` files, invite files and Google Calendar links. Events name the student without their student number.
- **Privacy:** names, student numbers and marks can be hidden on screen, and Supervisor can start with names hidden (Settings › Privacy). The registration numbers of external students are hidden until revealed, and they are never placed in calendar or invite files.

![Student details](docs/screenshots/student.png)

Recording a pending module:

![Recording a pending module](docs/screenshots/modules.gif)

Opening the RAR notes of a student:

![Opening RAR notes](docs/screenshots/rar.gif)

Entering a student timetable:

![Student timetable](docs/screenshots/timetable.png)

The calendar, month view:

![Calendar](docs/screenshots/calendar.png)

## Data safety

Supervisor holds personal data about students, so the protection of the data file and the recovery of its contents depend on the measures below.

### Storage and encryption

- All records are stored in **one encrypted file**, protected by a password.
- New passwords require **at least 12 characters**. A short memorable sentence is suitable.
- **The password cannot be recovered.** The password must be retained, and a backup of the file must be kept.
- The default location of the file is as follows:
  - Linux: `~/.local/share/supervisor/data.svt`
  - Windows: `%APPDATA%\Supervisor\data\data.svt`
  - macOS: `~/Library/Application Support/Supervisor/data.svt`
- A file in another location, such as a synced folder, can be opened or created from the unlock screen.
- Exported `.ics` files are **not** encrypted.

### Saving and locking

- Changes are saved automatically. A backup of the file as it was at unlocking is kept with the extension `.bak`.
- **Save** (_Saved_ at the bottom of the sidebar, or `Ctrl+S`) saves immediately without locking. The backup then holds that version, which allows a return to it if later changes prove incorrect.
- **Lock** (bottom of the sidebar, or `Ctrl+L`) saves all changes and closes the data. The password is required to open it again. The application also locks after **10 minutes** of inactivity. This period can be changed in Settings › Security.
- If saving fails, for example because a network drive is disconnected, the application reports the failure. It does not lock or close until the changes are saved, unless the user chooses to discard them.
- If the data file opened last isn't there when Supervisor starts, for example because a USB stick or network drive isn't connected, the unlock screen says so. It does not offer to create a new file in its place.
- A data file can be open in only one Supervisor window at a time. If the file is changed elsewhere while open, for example on another computer sharing the file, the application asks before replacing that version and keeps it as the `.bak`.
- Sync services (OneDrive, Dropbox) sometimes put back a version of the file that Supervisor saved a moment earlier. Supervisor recognises its own earlier saves and saves over them without asking, as nothing in them is lost.
- **Manual saving:** if the file in a synced folder still keeps reporting that it was changed somewhere else, saving can be set to **Only when I click Save** (Settings › Security, or from the warning itself). Changes are then saved with **Save** at the bottom of the sidebar or `Ctrl+S`, and when the application locks. Closing the window with unsaved changes asks whether to save them first.

### Sensitive records

- RAR notes are stored in the encrypted file. The password is requested each time they are opened, and the notes are never placed in calendar or invite files.
- The marks of pending modules are shown as dots until revealed.

### Backup copy (optional)

A backup copy is enabled in Settings › Backup copy with **Choose folder…**. The folder should be on another drive, a USB stick or a synced folder, and not where the data file is kept. Each save then replaces a copy of the data file in that folder, with a name such as `data-backup-1a2b3c4d.svt`, so that the failure of one disk does not affect both files.

- The copy is **encrypted to the same standard as the data file** and opens with the same password, and with the same key file if one is in use.
- To use the copy, select **Open another file…** on the unlock screen and choose the copy. The application then continues from that file.
- The copy always holds the latest save. Earlier versions are available only from the `.bak` next to the data file.
- If the folder cannot be reached, the data file is still saved as usual. A message reports the problem, and **Saved** at the bottom of the sidebar shows a warning. The copy resumes on the next save, or with **Back up now**.
- A change of password also updates the copy, provided that the folder can be reached.
- The folder is remembered **on the current computer only**, so it must be chosen on each computer. Disabling the copy or changing the folder leaves the old copy in place, and it must be deleted manually if it is no longer needed.
- **The backup of the key file must not be kept in the same folder.** Together, they would allow anyone with access to that folder to open the copy with the password alone.

### Key file (optional)

A data file in a synced or shared folder (OneDrive, Dropbox or a network drive) can be protected by a **key file** in addition to the password. The key file is a small file kept on each computer in use, and never next to the data file. Without it, a copy of the data file cannot be opened, even with the correct password.

**Activation:** in Settings › Key file, enter the password and select **Add key file…**. The application saves the key file on the computer and asks for a backup copy to be saved before activation. The backup should be kept in a safe place, such as a USB stick or an attachment in a password manager (KeePassXC or Bitwarden).

**Other computers:** open the data file as usual. The application reports that the key file is missing. Select **Import key file…** and choose the backup copy. This step is required once on each computer.

The key file is kept in the following locations:

| Computer | Key file                                   | To open the folder                                                                                |
| -------- | ------------------------------------------ | ------------------------------------------------------------------------------------------------- |
| Linux    | `~/.config/supervisor/key.bin`             | In the file manager, press `Ctrl+H` to show hidden folders                                        |
| Windows  | `%APPDATA%\Supervisor\config\key.bin`      | Press `Win+R`, paste `%APPDATA%\Supervisor\config`, press Enter                                   |
| macOS    | `~/Library/Preferences/Supervisor/key.bin` | In Finder, choose Go › Go to Folder… (`Shift+Cmd+G`) and paste `~/Library/Preferences/Supervisor` |

As an alternative to **Import key file…**, the backup can be copied into that folder manually (the folder is created if absent) and renamed `key.bin`. On Linux, `chmod 600 ~/.config/supervisor/key.bin` is also required.

- **The key file and its backup must never be kept in the same folder as the data file.** In that case the key file provides no protection.
- **If every copy of the key file is lost, the data cannot be opened**, even with the correct password.
- Copies of the data file made before activation, such as older backups or the version history of a sync service, still open with the password alone.
- The key file is removed in Settings › Key file with **Remove key file**.

## Getting started

1. Set a password on first launch.
2. In **Settings**, enter the academic year and the date on which week 1 starts in each semester.
3. In **Settings › Invitations**, enter your name and email. They are used for invitations and to find your students in spreadsheets.
4. Add students with **Add student** (`Ctrl+N`), or with **Import…** (see below), and complete the remaining fields in the details panel.

The keyboard button next to **Settings** (or `F1`) lists the keyboard shortcuts.

### A new academic year

Students change each year, so **Start new academic year…** (Settings › Academic year) sets up the next one in one step:

- **Last year's students:** tick the groups whose year is over. Project, placement, advisee and marking students are ticked; research students, who carry on, are not. They are archived (hidden, and brought back with **Show archived**) or, if chosen, deleted. A student who also has a role you keep stays as they are. Students archived in earlier years can be deleted at the same time.
- **Dates:** the semester dates are suggested 52 weeks on, so each keeps its weekday. Coursework set by teaching week follows them. Fixed dates (coursework deadlines, marking deadlines, MSc and placement report dates, placement visit dates) are listed, and can be moved on 52 weeks, cleared or kept.
- **Undo:** the data as it was is saved first and kept as the `.bak`, until **Save** is next clicked or the file is next unlocked.

### Appearance and window

Settings › Appearance holds the look of the application:

- **Mode:** light or dark (also the moon button at the bottom of the sidebar).
- **Palette:** Cream, Paper (the sidebar on paper too), Slate (cool grey) or Sage (green-grey). Text and coloured labels keep WCAG AA contrast in each palette, light and dark.
- **Size:** for text and controls that look too large or too small on a screen; `Ctrl +` and `Ctrl −` do the same.

The mode, the palette and the size are kept on each computer separately, in a small `preferences.toml` on that computer rather than in the data file, so a laptop and a large monitor can each have their own; the unlock screen uses them too. A computer that has not yet chosen a mode starts from the one held in data files saved by versions before 0.12. So is the window: it opens maximised the first time, and afterwards at the size it was left. On a wide window, Settings lists its sections beside them, to go straight to one.

### Importing from a spreadsheet

**Import…** appears in every list except the research lists. It reads `.xlsx`, `.xls` and `.ods` files.

- Students are read from the **first sheet** of the file. Another sheet listing the same students by B number (for example the _FYP Poster arrangements_ sheet of the poster list) fills in what the first sheet leaves out, such as the poster number or a missing second marker. Rows that hold only a B number are skipped. A list of people by _Name_ and _Email_ on another sheet (for example the SUST and Ulster supervisors on the second sheet of the SUST allocations) fills in the emails the first sheet leaves out, matched by name. When two people share a name, the department in brackets after it, such as _(Mechanical Eng)_, is compared with the student's course; if that doesn't decide, the email is left empty.
- The columns are recognised by the words in their headings, in any order and with any capitals or punctuation. Other columns are ignored.

  | Heading, for example                                                                                     | Fills in                                                                        |
  | -------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
  | _B Number_, _Registration_, _Student ID_                                                                 | B number                                                                        |
  | _Name_, or _First Name_ and _Last Name_                                                                  | Name (_Last, First_ is turned round)                                            |
  | _E-Mail_, _UU Email_                                                                                     | Email                                                                           |
  | _Course_, _Programme_, _Major_ (not _Course Code_ or _Programme Code_)                                   | Course                                                                          |
  | _Supervisor_, _FYP Supervisor_, _UU Supervisor_, _Supervisor Email_, _Academic visitors email_, _Mentor_ | Used to find your students; for marking, the student's supervisor               |
  | _Project Title_, _Title of the project_                                                                  | Project title                                                                   |
  | _SUST Supervisor_, _SUST Supervisor Email_                                                               | SUST supervisor (SUST students)                                                 |
  | _Second Marker_, _2nd Marker_, _Second Marker Email_                                                     | Second marker (other project students); for marking, used to find your students |
  | _Poster Number_, _Poster_                                                                                | Poster number                                                                   |
  | _SUST Email_                                                                                             | The student's SUST email                                                        |
  | _Placement_, _Company_, _Employer_                                                                       | Placement company                                                               |
  | _Line Manager_, _Workplace Mentor_, _Line Manager Email_, _Professional Email_                           | Placement details                                                               |

- The rows with your email, or your name, as supervisor, academic visitor or mentor are ticked; in the marking lists, those with you as second marker. Names match whatever their titles, capitals, punctuation and order (_Surname, Dr Name_ is _Name Surname_). A _SUST Supervisor_ column never counts as yours. The rows of other staff are hidden.
- **Filter by** chooses whose rows are shown: **You**, **Everyone**, or one supervisor or academic visitor of the sheet. Choosing one person ticks their rows, which helps when your rows are not found automatically. **Everyone** leaves the ticks as they are.
- Students already in Supervisor are matched by their B number. A student who is already in the list is not added again, but when the sheet has details still empty in Supervisor (for example the poster number), the row is marked **Fills in details** and, if ticked, those details are filled in; nothing already typed is replaced. A student in another list, such as an advisee, receives the project, placement, advisee or marking role in the same record, and an archived student is restored.
- For project students, and projects marked as second marker, the course of each row is chosen in the dialog. It starts as the course named in the row's course column, if any, or else the course of the list in which **Import…** was selected. SUST is not offered for marking.

## Installation

[Rust](https://rustup.rs) 1.95 or newer is required on every platform.

### Linux

On Debian or Ubuntu, first install `libxkbcommon-dev` and `libwayland-dev`. Then run the following:

```sh
./install.sh                       # build and install for the current user
./install.sh --path=~/Documents/   # also keep the data file in ~/Documents
./install.sh --uninstall           # remove the application and keep the data
```

The script adds `supervisor` to `~/.local/bin` and places it in the application launcher with its icon.

### Windows

1. Install Rust from [rustup.rs](https://rustup.rs). When prompted, install the Visual Studio Build Tools with **Desktop development with C++**.
2. Build the application:

   ```powershell
   cargo build --release
   ```

3. Copy `target\release\supervisor.exe` to a permanent location, such as `%LOCALAPPDATA%\Programs\Supervisor\`. It can be pinned to Start or given a desktop shortcut from its context menu.

To update, build again and replace the executable. The data is stored separately and is not affected.

Only the executable is needed on another PC. If Windows displays _"Windows protected your PC"_, select _More info_ and then _Run anyway_. If it reports that _VCRUNTIME140.dll was not found_, install the [Visual C++ Redistributable](https://aka.ms/vc14/vc_redist.x64.exe).

### macOS

1. Install the developer tools with `xcode-select --install`, and Rust from [rustup.rs](https://rustup.rs).
2. Build and install the application:

   ```sh
   cargo build --release
   sudo cp target/release/supervisor /usr/local/bin/
   ```

3. Run `supervisor` from the Terminal.

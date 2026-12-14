//! Data model: students, their roles (project, placement, advisee, PhD) and settings.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Duration, Months, NaiveDate, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Files from before version 2 have their modules brought up to date on
/// opening (`Database::upgrade`).
pub const DB_VERSION: u32 = 2;

/// How long before a PhD student's visa ends to flag it on the dashboard.
const VISA_WARNING_DAYS: i64 = 90;
/// How long before a Brazilian grant ends to flag it on the dashboard...
const GRANT_WARNING_DAYS: i64 = 90;
/// ...and for how long after it ended.
const GRANT_ENDED_DAYS: i64 = 30;

// ---------------------------------------------------------------------------
// Enums
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Semester {
    #[default]
    S1,
    S2,
    FullYear,
}

impl Semester {
    pub const ALL: [Semester; 3] = [Semester::S1, Semester::S2, Semester::FullYear];

    pub fn label(self) -> &'static str {
        match self {
            Semester::S1 => "Semester 1",
            Semester::S2 => "Semester 2",
            Semester::FullYear => "Full year",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TriState {
    #[default]
    Unknown,
    Yes,
    No,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ReplyStatus {
    /// Not contacted yet, or contacted and waiting.
    #[default]
    Awaiting,
    Replied,
    /// The student ignored the message.
    NoReply,
}

/// Why `contacted` can't be when a student was contacted, given their reply.
pub fn contact_date_problem(contacted: NaiveDate, replied: Option<NaiveDate>, today: NaiveDate) -> Option<&'static str> {
    if contacted > today {
        Some("This date is in the future.")
    } else if replied.is_some_and(|r| contacted > r) {
        Some("This is after their reply. If they wrote first, leave this date empty.")
    } else {
        None
    }
}

/// Why `replied` can't be when a student replied. Without a date for the
/// contact, as when they wrote first, it only can't be in the future.
pub fn reply_date_problem(replied: NaiveDate, contacted: Option<NaiveDate>, today: NaiveDate) -> Option<&'static str> {
    if replied > today {
        Some("This date is in the future.")
    } else if contacted.is_some_and(|c| replied < c) {
        Some("This is before you contacted them. If they wrote first, clear the date you contacted them.")
    } else {
        None
    }
}

impl ReplyStatus {
    pub fn label(self) -> &'static str {
        match self {
            ReplyStatus::Awaiting => "Awaiting reply",
            ReplyStatus::Replied => "Replied",
            ReplyStatus::NoReply => "No reply",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum VisitMode {
    #[default]
    Online,
    FaceToFace,
}

impl VisitMode {
    pub fn label(self) -> &'static str {
        match self {
            VisitMode::Online => "Online",
            VisitMode::FaceToFace => "Face-to-face",
        }
    }
}

/// Service used for an online meeting.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Platform {
    #[default]
    Teams,
    GoogleMeet,
    Zoom,
}

impl Platform {
    pub const ALL: [Platform; 3] = [Platform::Teams, Platform::GoogleMeet, Platform::Zoom];

    pub fn label(self) -> &'static str {
        match self {
            Platform::Teams => "Teams",
            Platform::GoogleMeet => "Google Meet",
            Platform::Zoom => "Zoom",
        }
    }
}

// ---------------------------------------------------------------------------
// Settings & modules
// ---------------------------------------------------------------------------

/// Who marks a coursework of a project student.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Markers {
    /// The supervisor and the second marker, who then agree the mark.
    #[default]
    Both,
    /// The supervisor alone (e.g. MEC526, or the MEng interim report).
    Supervisor,
    /// The second marker alone (the poster).
    Second,
}

impl Markers {
    pub const ALL: [Markers; 3] = [Markers::Both, Markers::Supervisor, Markers::Second];

    pub fn label(self) -> &'static str {
        match self {
            Markers::Both => "Supervisor + 2nd marker",
            Markers::Supervisor => "Supervisor only",
            Markers::Second => "2nd marker only",
        }
    }

    /// The supervisor gives a mark.
    pub fn supervisor(self) -> bool {
        self != Markers::Second
    }

    /// The second marker gives a mark.
    pub fn second(self) -> bool {
        self != Markers::Supervisor
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct CourseworkTemplate {
    pub id: Uuid,
    pub title: String,
    /// Teaching week the coursework is due (relative to the semester start).
    pub week: Option<u8>,
    /// An explicit deadline; takes precedence over `week`.
    pub deadline: Option<NaiveDate>,
    pub markers: Markers,
    /// Share of the module mark, in percent, when known.
    pub weight: Option<u8>,
    /// Marks and feedback are due this many working days after the
    /// student's deadline (20 by the university's regulations). Older files
    /// counted weeks (`mark_weeks`), which is no longer read: their
    /// courseworks get the 20 working days.
    pub mark_days: Option<u8>,
    /// Marks are due on this date; takes precedence over `mark_days`. A
    /// student's extension moves it on by as many days.
    pub mark_by: Option<NaiveDate>,
}

impl Default for CourseworkTemplate {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            title: "New coursework".into(),
            week: None,
            deadline: None,
            markers: Markers::Both,
            weight: None,
            mark_days: Some(MARKING_WORKING_DAYS),
            mark_by: None,
        }
    }
}

impl CourseworkTemplate {
    /// The explicit date, or else the start of teaching `week` counted from
    /// the semester's week-1 start date, vacation weeks left out.
    pub fn resolve_deadline(&self, semester_start: Option<NaiveDate>, breaks: &[Break]) -> Option<NaiveDate> {
        self.deadline.or_else(|| {
            let week = self.week?;
            Some(teaching_week_start(semester_start?, breaks, i64::from(week.max(1))))
        })
    }

    fn new(title: &str, week: Option<u8>) -> Self {
        Self {
            title: title.into(),
            week,
            ..Default::default()
        }
    }

    fn marked(title: &str, markers: Markers, weight: Option<u8>) -> Self {
        Self {
            title: title.into(),
            markers,
            weight,
            ..Default::default()
        }
    }

    /// The poster, marked at the poster session.
    pub fn is_poster(&self) -> bool {
        self.title.to_lowercase().contains("poster")
    }
}

impl Module {
    /// The module mark: the courseworks' final marks, by their weights.
    /// Only when every coursework has a weight and a final mark.
    pub fn weighted_mark(&self, marks: &HashMap<Uuid, CwStatus>) -> Option<f64> {
        if self.courseworks.is_empty() {
            return None;
        }
        let mut total = 0.0;
        let mut weights = 0.0;
        for cw in &self.courseworks {
            let weight = f64::from(cw.weight?);
            total += weight * marks.get(&cw.id)?.final_mark(cw.markers)?;
            weights += weight;
        }
        (weights > 0.0).then(|| total / weights)
    }

    /// The weights add up to this, when every coursework has one and they
    /// don't make 100%.
    pub fn weights_off(&self) -> Option<u32> {
        let weights: Option<Vec<u8>> = self.courseworks.iter().map(|cw| cw.weight).collect();
        let sum: u32 = weights?.iter().map(|&w| u32::from(w)).sum();
        (!self.courseworks.is_empty() && sum != 100).then_some(sum)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Module {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub semester: Semester,
    /// `Programme::id`s this module applies to.
    pub applies_to: Vec<String>,
    pub courseworks: Vec<CourseworkTemplate>,
    /// Placement modules: the day each visit (1 and 2) is to be done by.
    pub visit_by: [Option<NaiveDate>; 2],
    /// Placement modules: the day the mark of each visit is to be entered by.
    pub visit_mark_by: [Option<NaiveDate>; 2],
}

impl Default for Module {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            code: "NEW".into(),
            name: "New module".into(),
            semester: Semester::S1,
            applies_to: Vec::new(),
            courseworks: Vec::new(),
            visit_by: [None; 2],
            visit_mark_by: [None; 2],
        }
    }
}

/// A course whose project students are supervised (BEng, MEng, …).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Programme {
    /// Key stored on students and modules. The built-in courses keep the
    /// names of the old fixed list, so older data files load unchanged.
    pub id: String,
    pub name: String,
    pub short: String,
    /// Sidebar list it is shown in; courses sharing a list appear together.
    pub list: String,
}

impl Default for Programme {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: "New course".into(),
            short: "New".into(),
            list: "Other".into(),
        }
    }
}

impl Programme {
    /// The sidebar list, "Other" when left blank.
    pub fn list_name(&self) -> &str {
        match self.list.trim() {
            "" => "Other",
            list => list,
        }
    }
}

pub fn default_programmes() -> Vec<Programme> {
    let p = |id: &str, name: &str, short: &str, list: &str| Programme {
        id: id.into(),
        name: name.into(),
        short: short.into(),
        list: list.into(),
    };
    vec![
        p("BEng", "BEng (MEC526 + MEC528)", "BEng", "BEng"),
        p("MEng", "MEng (EEE840)", "MEng", "MEng"),
        p(
            "MEngGermany",
            "MEng – Germany (EEE802)",
            "MEng (DE)",
            "MEng",
        ),
        p("Sust", "SUST (MEC526 + MEC528, China)", "SUST", "SUST"),
    ]
}

/// Teaching weeks per semester when no end of teaching is set.
pub const TEACHING_WEEKS: i64 = 12;

/// What a holiday means for teaching.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BreakKind {
    /// No lectures and no meetings: the teaching weeks stop counting, and
    /// repeating meetings skip it (Christmas, Easter).
    #[default]
    Vacation,
    /// No lectures, but meetings go on, and repeating research meetings
    /// carry on through it when it follows teaching (revision week, reading
    /// week); those of undergraduates stop when teaching ends.
    NoLectures,
}

impl BreakKind {
    pub const ALL: [BreakKind; 2] = [BreakKind::Vacation, BreakKind::NoLectures];

    pub fn label(self) -> &'static str {
        match self {
            BreakKind::Vacation => "Vacation",
            BreakKind::NoLectures => "No lectures",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            BreakKind::Vacation => "No lectures or meetings: the teaching weeks stop counting, and repeating meetings skip it",
            BreakKind::NoLectures => "No lectures, but you can still meet students. Right after teaching (revision week), repeating research meetings carry on through it; project and advisee meetings stop when teaching ends",
        }
    }
}

/// A holiday in the academic year: a vacation or a week without lectures.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Break {
    pub id: Uuid,
    pub name: String,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub kind: BreakKind,
}

impl Default for Break {
    fn default() -> Self {
        Self { id: Uuid::new_v4(), name: "Vacation".into(), start: None, end: None, kind: BreakKind::Vacation }
    }
}

impl Break {
    #[cfg(test)]
    pub fn new(name: &str, start: NaiveDate, end: NaiveDate, kind: BreakKind) -> Self {
        Self { name: name.into(), start: Some(start), end: Some(end), kind, ..Default::default() }
    }

    /// Both dates set, in order.
    pub fn dates(&self) -> Option<(NaiveDate, NaiveDate)> {
        let (start, end) = (self.start?, self.end?);
        (start <= end).then_some((start, end))
    }

    pub fn contains(&self, date: NaiveDate) -> bool {
        self.dates().is_some_and(|(start, end)| (start..=end).contains(&date))
    }

    /// Whether it takes up most of the weekdays of the seven days from
    /// `from`, so that week is a week off (a bank holiday Monday before a
    /// revision week, say, doesn't stop it).
    pub fn covers_week(&self, from: NaiveDate) -> bool {
        (0..7)
            .map(|d| from + Duration::days(d))
            .filter(|d| d.weekday().num_days_from_monday() < 5 && self.contains(*d))
            .count()
            >= 3
    }
}

/// The vacation that makes the seven days from `from` a week off, if any.
fn vacation_week(breaks: &[Break], from: NaiveDate) -> Option<&Break> {
    breaks.iter().find(|b| b.kind == BreakKind::Vacation && b.covers_week(from))
}

/// First day of teaching week `week` (from 1) of a semester whose week 1
/// starts on `start`: vacation weeks don't count.
pub fn teaching_week_start(start: NaiveDate, breaks: &[Break], week: i64) -> NaiveDate {
    let mut counted = 0;
    let mut from = start;
    // Bounded, in case of a vacation set over years.
    for _ in 0..520 {
        if vacation_week(breaks, from).is_none() {
            counted += 1;
            if counted >= week {
                break;
            }
        }
        from += Duration::weeks(1);
    }
    from
}

/// A day staff work: a weekday not in a vacation. A week without lectures
/// (revision week, say) is a working week.
pub fn is_working_day(breaks: &[Break], date: NaiveDate) -> bool {
    date.weekday().num_days_from_monday() < 5 && !breaks.iter().any(|b| b.kind == BreakKind::Vacation && b.contains(date))
}

/// `date` if it is a working day, or else the next one.
pub fn next_working_day(breaks: &[Break], date: NaiveDate) -> NaiveDate {
    let mut day = date;
    // Bounded, in case of a vacation set over years.
    for _ in 0..3660 {
        if is_working_day(breaks, day) {
            return day;
        }
        day += Duration::days(1);
    }
    date
}

/// The day `days` working days after `deadline`: a deadline on a weekend or
/// in a vacation counts from the next working day, and weekends and
/// vacations are left out of the count. With the 20 working days of the
/// regulations, a deadline on a Monday with no holiday in between gives the
/// Monday four weeks on.
pub fn working_days_after(breaks: &[Break], deadline: NaiveDate, days: u8) -> NaiveDate {
    let mut day = next_working_day(breaks, deadline);
    for _ in 0..days {
        day = next_working_day(breaks, day + Duration::days(1));
    }
    day
}

/// What a date is in the academic year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period<'a> {
    Teaching(Semester, i64),
    Break(&'a Break),
    /// Week of the summer semester.
    Summer(i64),
    Outside,
}

/// What a module's "Applies to" holds for the placement module, beside the
/// ids of courses. Courses added in Settings get a UUID, so they can't clash.
pub const PLACEMENT_MODULE: &str = "Placement";

/// Days before marks are due that the dashboard starts to remind.
pub const MARKING_REMINDER_DAYS: u32 = 3;

/// Marks and feedback are due this many working days after the deadline,
/// by the university's regulations.
pub const MARKING_WORKING_DAYS: u8 = 20;

/// Days before a placement visit is to be done by that the dashboard
/// reminds you, while it isn't booked.
pub const VISIT_REMINDER_DAYS: i64 = 28;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    pub academic_year: String,
    pub sem1_start: Option<NaiveDate>,
    pub sem2_start: Option<NaiveDate>,
    /// Last day of teaching (exams follow); defaults to Friday of week 12.
    pub sem1_teaching_end: Option<NaiveDate>,
    pub sem2_teaching_end: Option<NaiveDate>,
    /// Vacations and weeks without lectures.
    pub breaks: Vec<Break>,
    /// The summer semester, when MSc students often do their project.
    pub summer_start: Option<NaiveDate>,
    pub summer_end: Option<NaiveDate>,
    pub programmes: Vec<Programme>,
    pub modules: Vec<Module>,
    /// Light or dark mode, kept per computer since v0.12 (see
    /// `storage::dark_mode`). Still read from older data files, to start a
    /// computer that has no choice of its own yet; no longer written.
    #[serde(skip_serializing)]
    pub dark_mode: bool,
    pub upcoming_days: u32,
    /// Organiser of invite files. Kept in the encrypted file like everything else.
    pub my_name: String,
    pub my_email: String,
    /// Optional reusable Teams meeting link, put into invites for Teams meetings.
    pub teams_link: String,
    /// Calendar exports include you as organiser and the students as guests.
    pub export_with_guests: bool,
    /// Lock after this many minutes without input; 0 = never.
    pub auto_lock_minutes: u32,
    /// Deadlines suggested for external students on Brazilian programmes.
    pub br_rules: Vec<BrRule>,
    /// Show external students' registration numbers (sometimes a national
    /// ID such as the CPF or National Insurance number) as dots until revealed.
    pub hide_external_ids: bool,
    pub reveal_needs_password: bool,
    /// Open in privacy mode, with names hidden until "Show names".
    pub start_private: bool,
    /// Calendar weeks start on Sunday rather than Monday.
    pub week_starts_sunday: bool,
    /// From this many pending modules, the student talks to the course director.
    pub course_director_from: u32,
    /// From this many pending modules, the student talks to the Head of School.
    pub head_of_school_from: u32,
    /// Remind me this many days before my marks are due.
    pub marking_reminder_days: u32,
    /// When marks for MSc dissertations I second-mark are due, unless a
    /// student has their own date.
    pub msc_mark_by: Option<NaiveDate>,
    /// When marks for placement reports are due, unless a student has their own date.
    pub placement_report_mark_by: Option<NaiveDate>,
    /// Save only when asked (Save, Ctrl+S, locking), not after each change:
    /// for a data file in a synced folder whose sync service trips over
    /// frequent saves.
    pub manual_save: bool,
    /// Sections of the sidebar folded away ("Research", say).
    pub folded_sections: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            academic_year: "2026/27".into(),
            sem1_start: None,
            sem2_start: None,
            sem1_teaching_end: None,
            sem2_teaching_end: None,
            breaks: Vec::new(),
            summer_start: None,
            summer_end: None,
            programmes: default_programmes(),
            modules: default_modules(),
            dark_mode: false,
            upcoming_days: 14,
            my_name: String::new(),
            my_email: String::new(),
            teams_link: String::new(),
            export_with_guests: true,
            auto_lock_minutes: 10,
            br_rules: default_br_rules(),
            hide_external_ids: true,
            reveal_needs_password: false,
            start_private: false,
            week_starts_sunday: false,
            course_director_from: 2,
            head_of_school_from: 3,
            marking_reminder_days: MARKING_REMINDER_DAYS,
            msc_mark_by: None,
            placement_report_mark_by: None,
            manual_save: false,
            folded_sections: Vec::new(),
        }
    }
}

/// EEE840 and EEE802: the interim report (supervisor), the poster (second
/// marker) and the dissertation (both), 10%, 10% and 80%.
fn meng_courseworks() -> Vec<CourseworkTemplate> {
    vec![
        CourseworkTemplate::marked("Interim report", Markers::Supervisor, Some(10)),
        CourseworkTemplate::marked("Poster", Markers::Second, Some(10)),
        CourseworkTemplate::marked("Dissertation", Markers::Both, Some(80)),
    ]
}

pub fn default_modules() -> Vec<Module> {
    let module = |code: &str, name: &str, semester, programmes: &[&str], cws| Module {
        code: code.into(),
        name: name.into(),
        semester,
        applies_to: programmes.iter().map(|p| p.to_string()).collect(),
        courseworks: cws,
        ..Default::default()
    };
    vec![
        module(
            "MEC526",
            "Research Methods and Management",
            Semester::S1,
            &["BEng"],
            vec![
                CourseworkTemplate {
                    markers: Markers::Supervisor,
                    weight: Some(50),
                    ..CourseworkTemplate::new("Coursework 1", Some(8))
                },
                CourseworkTemplate {
                    markers: Markers::Supervisor,
                    weight: Some(50),
                    ..CourseworkTemplate::new("Coursework 2", Some(12))
                },
            ],
        ),
        module(
            "MEC528",
            "BEng Hons Final Year Project",
            Semester::S2,
            &["BEng"],
            vec![
                CourseworkTemplate::marked("Poster", Markers::Second, Some(10)),
                CourseworkTemplate::marked("Dissertation", Markers::Both, Some(90)),
            ],
        ),
        module(
            "MEC526",
            "Research Methods and Management (SUST)",
            Semester::S1,
            &["Sust"],
            Vec::new(),
        ),
        module(
            "MEC528",
            "BEng Hons Final Year Project (SUST)",
            Semester::S2,
            &["Sust"],
            Vec::new(),
        ),
        module(
            "EEE840",
            "MEng Final Year Dissertation",
            Semester::FullYear,
            &["MEng"],
            meng_courseworks(),
        ),
        module(
            "EEE802",
            "MEng Final Year Dissertation",
            Semester::FullYear,
            &["MEngGermany"],
            meng_courseworks(),
        ),
    ]
}

impl Settings {
    pub fn semester_start(&self, semester: Semester) -> Option<NaiveDate> {
        match semester {
            Semester::S1 | Semester::FullYear => self.sem1_start,
            Semester::S2 => self.sem2_start,
        }
    }

    /// Friday of the last teaching week, counted from the week-1 start
    /// date; vacation weeks don't count.
    pub fn default_teaching_end(start: NaiveDate, breaks: &[Break]) -> NaiveDate {
        let last = teaching_week_start(start, breaks, TEACHING_WEEKS);
        last - Duration::days(i64::from(last.weekday().num_days_from_monday())) + Duration::days(4)
    }

    /// Last day of teaching: the date set in Settings, or Friday of week 12.
    pub fn teaching_end(&self, semester: Semester) -> Option<NaiveDate> {
        let end = match semester {
            Semester::S1 | Semester::FullYear => self.sem1_teaching_end,
            Semester::S2 => self.sem2_teaching_end,
        };
        end.or_else(|| {
            self.semester_start(semester)
                .map(|start| Self::default_teaching_end(start, &self.breaks))
        })
    }

    /// The holiday `date` is in.
    pub fn break_on(&self, date: NaiveDate) -> Option<&Break> {
        self.breaks.iter().find(|b| b.contains(date))
    }

    /// Whether `date` is in a vacation, when repeating meetings don't happen.
    pub fn in_vacation(&self, date: NaiveDate) -> bool {
        self.breaks.iter().any(|b| b.kind == BreakKind::Vacation && b.contains(date))
    }

    /// Week of the summer semester `date` is in.
    pub fn summer_week(&self, date: NaiveDate) -> Option<i64> {
        let (start, end) = (self.summer_start?, self.summer_end?);
        (start..=end).contains(&date).then(|| (date - start).num_days() / 7 + 1)
    }

    /// What `date` is: a teaching week, a holiday, the summer semester or
    /// none of these.
    pub fn period(&self, date: NaiveDate) -> Period<'_> {
        if let Some(b) = self.break_on(date) {
            return Period::Break(b);
        }
        if let Some((sem, week)) = self.teaching_week(date) {
            return Period::Teaching(sem, week);
        }
        if let Some(b) = self.breaks.iter().find(|b| b.kind == BreakKind::Vacation && b.covers_week(self.week_start(date))) {
            return Period::Break(b);
        }
        match self.summer_week(date) {
            Some(week) => Period::Summer(week),
            None => Period::Outside,
        }
    }

    /// What a calendar week starting on `first` is: taught if any of its
    /// weekdays is, a holiday if one takes up most of it.
    pub fn week_period(&self, first: NaiveDate) -> Period<'_> {
        let weekdays: Vec<NaiveDate> = (0..7)
            .map(|d| first + Duration::days(d))
            .filter(|d| d.weekday().num_days_from_monday() < 5)
            .collect();
        if let Some((sem, week)) = weekdays.iter().find_map(|d| self.teaching_week(*d)) {
            return Period::Teaching(sem, week);
        }
        if let Some(b) = self.breaks.iter().find(|b| b.covers_week(first)) {
            return Period::Break(b);
        }
        match weekdays.iter().find_map(|d| self.summer_week(*d)) {
            Some(week) => Period::Summer(week),
            None => Period::Outside,
        }
    }

    /// When a repeating meeting starting on `start` stops unless told
    /// otherwise, and what that is: the end of teaching, or, for research
    /// students (`Span::PastTeaching`), of a week without lectures right
    /// after it; or the end of the summer semester.
    pub fn default_repeat_end(&self, start: NaiveDate, span: Span) -> Option<(NaiveDate, String)> {
        if self.summer_week(start).is_some() {
            return Some((self.summer_end?, "end of the summer semester".into()));
        }
        let end = self.teaching_end(self.semester_of(start))?;
        if span == Span::Teaching {
            return Some((end, "end of teaching".into()));
        }
        let after = self
            .breaks
            .iter()
            .filter(|b| b.kind == BreakKind::NoLectures)
            .filter_map(|b| b.dates().map(|(from, to)| (from, to, b)))
            .filter(|(from, _, _)| *from > end && (*from - end).num_days() <= 7)
            .max_by_key(|(_, to, _)| *to);
        Some(match after {
            Some((_, to, b)) => (to, format!("end of {}", b.name.trim().to_lowercase())),
            None => (end, "end of teaching".into()),
        })
    }

    /// The semester a date belongs to (semester 2 once it has started).
    pub fn semester_of(&self, date: NaiveDate) -> Semester {
        if self.sem2_start.is_some_and(|s| date >= s) {
            Semester::S2
        } else {
            Semester::S1
        }
    }

    /// First day of the calendar week `date` is in (Monday, or Sunday).
    pub fn week_start(&self, date: NaiveDate) -> NaiveDate {
        let back = if self.week_starts_sunday {
            date.weekday().num_days_from_sunday()
        } else {
            date.weekday().num_days_from_monday()
        };
        date - Duration::days(i64::from(back))
    }

    /// Teaching week number of `date`, if it falls within teaching.
    /// Vacations don't count: none of their days is in a teaching week, and
    /// the weeks after them carry on from the week before.
    pub fn teaching_week(&self, date: NaiveDate) -> Option<(Semester, i64)> {
        let (sem, start) = [Semester::S1, Semester::S2].into_iter().find_map(|sem| {
            let start = self.semester_start(sem)?;
            let end = self.teaching_end(sem)?;
            (start..=end).contains(&date).then_some((sem, start))
        })?;
        let index = (date - start).num_days() / 7;
        let week_of = |i: i64| start + Duration::weeks(i);
        if self.in_vacation(date) || vacation_week(&self.breaks, week_of(index)).is_some() {
            return None;
        }
        let off = (0..index).filter(|i| vacation_week(&self.breaks, week_of(*i)).is_some()).count() as i64;
        Some((sem, index + 1 - off))
    }

    /// The semester with lectures on `date`: a teaching day not in a holiday.
    pub fn lectures_on(&self, date: NaiveDate) -> Option<Semester> {
        if self.break_on(date).is_some() {
            return None;
        }
        self.teaching_week(date).map(|(sem, _)| sem)
    }

    /// Deadline from the template alone (no per-student extension).
    pub fn template_deadline(&self, module: &Module, cw: &CourseworkTemplate) -> Option<NaiveDate> {
        cw.resolve_deadline(self.semester_start(module.semester), &self.breaks)
    }

    /// Deadline for one student, honouring a per-student override (extension).
    pub fn effective_deadline(
        &self,
        module: &Module,
        cw: &CourseworkTemplate,
        status: Option<&CwStatus>,
    ) -> Option<NaiveDate> {
        status
            .and_then(|s| s.deadline_override)
            .or_else(|| self.template_deadline(module, cw))
    }

    /// When marks for one student's coursework are due: the date set, moved
    /// on by the student's extension, or so many working days after their
    /// deadline.
    pub fn marking_deadline(
        &self,
        module: &Module,
        cw: &CourseworkTemplate,
        status: Option<&CwStatus>,
    ) -> Option<NaiveDate> {
        let due = self.effective_deadline(module, cw, status);
        match (cw.mark_by, cw.mark_days) {
            (Some(date), _) => {
                let extension = due
                    .zip(self.template_deadline(module, cw))
                    .map_or(Duration::zero(), |(due, planned)| (due - planned).max(Duration::zero()));
                Some(date + extension)
            }
            (None, Some(days)) => Some(self.working_days_after(due?, days)),
            (None, None) => None,
        }
    }

    /// A day staff work: a weekday not in a vacation. A week without
    /// lectures (revision week, say) is a working week.
    pub fn is_working_day(&self, date: NaiveDate) -> bool {
        is_working_day(&self.breaks, date)
    }

    /// The day `days` working days after `deadline` (see [`working_days_after`]).
    pub fn working_days_after(&self, deadline: NaiveDate, days: u8) -> NaiveDate {
        working_days_after(&self.breaks, deadline, days)
    }

    /// Working days from `from` to `to`, counting `to` but not `from`;
    /// negative when `to` is earlier.
    pub fn working_days_between(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        let (start, end, sign) = if to >= from { (from, to, 1) } else { (to, from, -1) };
        let count = start.iter_days().skip(1).take_while(|d| *d <= end).filter(|d| self.is_working_day(*d)).count();
        sign * count as i64
    }

    /// The modules placement students should be enrolled on.
    pub fn placement_modules(&self) -> impl Iterator<Item = &Module> {
        self.modules_for(PLACEMENT_MODULE)
    }

    /// When marks for an MSc dissertation or a placement report are due,
    /// unless the student has their own date.
    pub fn report_mark_by(&self, kind: MarkingKind) -> Option<NaiveDate> {
        match kind {
            MarkingKind::Project => None,
            MarkingKind::Msc => self.msc_mark_by,
            MarkingKind::Placement => self.placement_report_mark_by,
        }
    }

    /// Whether marks due `by` need a reminder `today`: overdue once the day
    /// has passed, pending from `marking_reminder_days` before.
    pub fn marking_alert(&self, by: NaiveDate, today: NaiveDate) -> Option<Severity> {
        if by < today {
            Some(Severity::Overdue)
        } else if by <= today + Duration::days(i64::from(self.marking_reminder_days)) {
            Some(Severity::Pending)
        } else {
            None
        }
    }

    /// The courseworks of a course a second marker marks (with the module
    /// they belong to): the poster and the dissertation.
    pub fn second_marked<'a>(&'a self, programme: &'a str) -> Vec<(&'a Module, &'a CourseworkTemplate)> {
        self.modules_for(programme)
            .flat_map(|m| m.courseworks.iter().filter(|cw| cw.markers.second()).map(move |cw| (m, cw)))
            .collect()
    }

    pub fn modules_for<'a>(&'a self, programme: &'a str) -> impl Iterator<Item = &'a Module> {
        self.modules
            .iter()
            .filter(move |m| m.applies_to.iter().any(|p| p == programme))
    }

    pub fn programme(&self, id: &str) -> Option<&Programme> {
        self.programmes.iter().find(|p| p.id == id)
    }

    /// Short label of a course, for chips and event titles.
    pub fn programme_short(&self, id: &str) -> String {
        self.programme(id)
            .map_or_else(|| id.to_string(), |p| p.short.clone())
    }

    /// Who a student with `pending` modules to carry needs to talk to.
    pub fn escalation(&self, pending: usize) -> Option<Escalation> {
        let pending = pending as u32;
        if pending == 0 {
            None
        } else if pending >= self.head_of_school_from {
            Some(Escalation::HeadOfSchool)
        } else if pending >= self.course_director_from {
            Some(Escalation::CourseDirector)
        } else {
            Some(Escalation::Advisor)
        }
    }

    /// Whether a course is taught at SUST: the built-in SUST course, or any
    /// course shown in the SUST list.
    pub fn is_sust(&self, id: &str) -> bool {
        id == "Sust"
            || self
                .programme(id)
                .is_some_and(|p| p.list_name().eq_ignore_ascii_case("SUST"))
    }

    /// Sidebar lists of project students, in the order courses are defined.
    pub fn programme_lists(&self) -> Vec<String> {
        let mut lists: Vec<String> = Vec::new();
        for p in &self.programmes {
            if !lists.iter().any(|l| l == p.list_name()) {
                lists.push(p.list_name().to_string());
            }
        }
        lists
    }

    /// Deadline rules of a Brazilian level, or the defaults if not in the file.
    pub fn br_rule(&self, level: BrLevel) -> BrRule {
        self.br_rules
            .iter()
            .find(|r| r.level == level)
            .cloned()
            .unwrap_or_else(|| BrRule::default_for(level))
    }
}

// ---------------------------------------------------------------------------
// Timetable
// ---------------------------------------------------------------------------

/// Days of the timetable grid, Monday first.
pub const TIMETABLE_DAYS: [&str; 5] = ["Mon", "Tue", "Wed", "Thu", "Fri"];
/// Hours of the grid. Lectures start at quarter past and finish on the hour,
/// so 9 is 09:15–10:00.
pub const TIMETABLE_HOURS: std::ops::RangeInclusive<u8> = 9..=18;
/// How long a meeting is taken to last: it has no end time of its own, and
/// calendar exports give it an hour too.
const MEETING_MINUTES: u32 = 60;

/// One busy hour of the week.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct BusySlot {
    /// 0 is Monday.
    pub day: u8,
    /// From quarter past this hour to the next full hour.
    pub hour: u8,
}

impl BusySlot {
    /// "09:15–10:00".
    pub fn label(self) -> String {
        BusyBlock::new(self.hour, self.hour).label()
    }
}

/// A stretch of busy time on one day; a two-hour lecture is one block, with
/// its break inside.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BusyBlock {
    pub start: NaiveTime,
    pub end: NaiveTime,
}

impl BusyBlock {
    /// From the first hour's quarter past to the end of the last. The hours
    /// must be in `TIMETABLE_HOURS`.
    fn new(first: u8, last: u8) -> Self {
        let time = |hour: u8, minute| NaiveTime::from_hms_opt(hour.into(), minute, 0).expect("an hour of the grid");
        Self {
            start: time(first, 15),
            end: time(last + 1, 0),
        }
    }

    /// "09:15–11:00".
    pub fn label(self) -> String {
        format!("{}–{}", self.start.format("%H:%M"), self.end.format("%H:%M"))
    }
}

/// A week of a meeting that falls in the student's busy time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Clash {
    /// The week as planned, which is how repeating meetings list their weeks.
    pub planned: NaiveDate,
    pub date: NaiveDate,
    pub time: NaiveTime,
    pub block: BusyBlock,
}

/// When a student is busy each week of teaching, per semester. Just the
/// times: it says nothing about what the lectures are.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Timetable {
    /// Kept sorted.
    pub s1: Vec<BusySlot>,
    pub s2: Vec<BusySlot>,
}

impl Timetable {
    pub fn is_empty(&self) -> bool {
        self.s1.is_empty() && self.s2.is_empty()
    }

    pub fn slots(&self, semester: Semester) -> &[BusySlot] {
        match semester {
            Semester::S2 => &self.s2,
            Semester::S1 | Semester::FullYear => &self.s1,
        }
    }

    pub fn slots_mut(&mut self, semester: Semester) -> &mut Vec<BusySlot> {
        match semester {
            Semester::S2 => &mut self.s2,
            Semester::S1 | Semester::FullYear => &mut self.s1,
        }
    }

    pub fn is_busy(&self, semester: Semester, slot: BusySlot) -> bool {
        self.slots(semester).binary_search(&slot).is_ok()
    }

    pub fn set_busy(&mut self, semester: Semester, slot: BusySlot, busy: bool) {
        let slots = self.slots_mut(semester);
        match (slots.binary_search(&slot), busy) {
            (Err(at), true) => slots.insert(at, slot),
            (Ok(at), false) => {
                slots.remove(at);
            }
            _ => {}
        }
    }

    /// The busy stretches of a day of the week, adjoining hours together.
    pub fn blocks(&self, semester: Semester, day: u8) -> Vec<BusyBlock> {
        let mut hours: Vec<u8> = self
            .slots(semester)
            .iter()
            .filter(|s| s.day == day && TIMETABLE_HOURS.contains(&s.hour))
            .map(|s| s.hour)
            .collect();
        hours.sort_unstable();
        hours.dedup();
        let mut blocks: Vec<BusyBlock> = Vec::new();
        for hour in hours {
            let next = BusyBlock::new(hour, hour);
            match blocks.last_mut() {
                Some(block) if block.end.hour() == u32::from(hour) => block.end = next.end,
                _ => blocks.push(next),
            }
        }
        blocks
    }

    /// The busy stretches of a date: none outside teaching or in a holiday,
    /// when there are no lectures, nor in a semester whose dates aren't set.
    pub fn blocks_on(&self, settings: &Settings, date: NaiveDate) -> Vec<BusyBlock> {
        match settings.lectures_on(date) {
            Some(semester) => self.blocks(semester, date.weekday().num_days_from_monday() as u8),
            None => Vec::new(),
        }
    }

    /// The busy stretch a meeting at `time` on `date` would overlap.
    pub fn clash(&self, settings: &Settings, date: NaiveDate, time: NaiveTime) -> Option<BusyBlock> {
        let minutes = |t: NaiveTime| t.hour() * 60 + t.minute();
        let (from, to) = (minutes(time), minutes(time) + MEETING_MINUTES);
        self.blocks_on(settings, date)
            .into_iter()
            .find(|b| from < minutes(b.end) && to > minutes(b.start))
    }

    /// The weeks of `m` still to come that clash. Cancelled and held weeks
    /// can't be changed any more, so they don't count.
    pub fn meeting_clashes(&self, m: &Meeting, span: Span, settings: &Settings, today: NaiveDate) -> Vec<Clash> {
        m.occurrences(settings, span)
            .into_iter()
            .filter(|o| !o.cancelled && !o.held && o.date() >= today)
            .filter_map(|o| {
                let (date, time) = (o.date(), o.time.or(m.time)?);
                self.clash(settings, date, time).map(|block| Clash {
                    planned: o.planned,
                    date,
                    time,
                    block,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Student records
// ---------------------------------------------------------------------------

/// Upper bound on the weeks generated for one repeating meeting.
pub const MAX_OCCURRENCES: usize = 60;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Meeting {
    pub id: Uuid,
    /// The date, or the first date of a repeating meeting.
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    /// For one-off meetings; repeating ones track this per week.
    pub held: bool,
    /// Online (Teams, Google Meet or Zoom) rather than in a room; older files call this `teams`.
    #[serde(alias = "teams")]
    pub online: bool,
    pub platform: Platform,
    /// Meeting link; Teams meetings without one use the link in Settings.
    pub link: String,
    /// Room or place for in-person meetings.
    pub location: String,
    pub repeat: Option<Repeat>,
    pub notes: String,
    /// UID of the calendar event it was imported from, if any.
    pub source: String,
}

impl Default for Meeting {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            date: None,
            time: None,
            held: false,
            online: false,
            platform: Platform::Teams,
            link: String::new(),
            location: String::new(),
            repeat: None,
            notes: String::new(),
            source: String::new(),
        }
    }
}

/// How long a repeating meeting runs when it is given no end of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Span {
    /// Undergraduates (project students and advisees): the teaching weeks
    /// of the semester only, and not a week without lectures after them.
    Teaching,
    /// Research students and imported events: on through a week without
    /// lectures straight after teaching (revision week, say).
    PastTeaching,
}

impl Span {
    /// The span of the meetings shown as `kind` in the calendar.
    pub fn of(kind: EventKind) -> Span {
        match kind {
            EventKind::FypMeeting | EventKind::AdviseeMeeting => Span::Teaching,
            _ => Span::PastTeaching,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Repeat {
    /// 1 = weekly, 2 = fortnightly, …
    pub every_weeks: u8,
    /// Last possible date; `None` means the end of teaching of the semester
    /// the meeting starts in, or later for some (see
    /// [`Settings::default_repeat_end`]).
    pub until: Option<NaiveDate>,
    /// Weeks that differ from the plan, keyed by their planned date.
    pub exceptions: Vec<Occurrence>,
}

impl Default for Repeat {
    fn default() -> Self {
        Self {
            every_weeks: 1,
            until: None,
            exceptions: Vec::new(),
        }
    }
}

/// One week of a meeting: moved, cancelled, held or with its own notes.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Occurrence {
    pub planned: NaiveDate,
    pub cancelled: bool,
    pub moved_to: Option<NaiveDate>,
    /// Replaces the meeting's usual time for this week.
    pub time: Option<NaiveTime>,
    pub held: bool,
    pub notes: String,
}

impl Occurrence {
    fn planned(date: NaiveDate) -> Self {
        Self {
            planned: date,
            ..Default::default()
        }
    }

    pub fn date(&self) -> NaiveDate {
        self.moved_to.unwrap_or(self.planned)
    }

    /// Moved or retimed (not just held or annotated).
    pub fn rescheduled(&self) -> bool {
        !self.cancelled && (self.moved_to.is_some_and(|d| d != self.planned) || self.time.is_some())
    }

    fn is_plain(&self) -> bool {
        *self == Self::planned(self.planned)
    }
}

impl Meeting {
    /// Calendar UID; shared by the full export and invite files.
    pub fn uid(&self) -> String {
        format!("meeting-{}", self.id)
    }

    /// UID of one week of a repeating meeting, when exported on its own.
    pub fn occurrence_uid(&self, planned: NaiveDate) -> String {
        format!("meeting-{}-{}", self.id, planned.format("%Y%m%d"))
    }

    /// Where it happens: empty for online meetings, which say so themselves.
    pub fn place(&self) -> String {
        if self.online {
            String::new()
        } else {
            self.location.trim().into()
        }
    }

    /// Last date a repeating meeting can fall on.
    pub fn repeat_end(&self, settings: &Settings, span: Span) -> Option<NaiveDate> {
        let repeat = self.repeat.as_ref()?;
        let start = self.date?;
        repeat
            .until
            .or_else(|| settings.default_repeat_end(start, span).map(|(end, _)| end))
    }

    /// Every week of a repeating meeting with its changes, or the single
    /// meeting itself. Without a known end only the first week is listed.
    /// Weeks in a vacation are left out.
    pub fn occurrences(&self, settings: &Settings, span: Span) -> Vec<Occurrence> {
        let Some(start) = self.date else {
            return Vec::new();
        };
        let Some(repeat) = &self.repeat else {
            return vec![Occurrence {
                held: self.held,
                ..Occurrence::planned(start)
            }];
        };
        let end = self.repeat_end(settings, span).unwrap_or(start);
        let step = Duration::weeks(i64::from(repeat.every_weeks.max(1)));
        let mut out = Vec::new();
        let mut date = start;
        while date <= end && out.len() < MAX_OCCURRENCES {
            // Vacation weeks are skipped, unless something was recorded for them.
            match repeat.exceptions.iter().find(|o| o.planned == date) {
                Some(o) => out.push(o.clone()),
                None if date != start && settings.in_vacation(date) => {}
                None => out.push(Occurrence::planned(date)),
            }
            date += step;
        }
        if out.is_empty() {
            out.push(Occurrence::planned(start));
        }
        out
    }

    /// The week planned for `planned`, with any changes made to it.
    pub fn occurrence(&self, planned: NaiveDate) -> Occurrence {
        self.repeat
            .as_ref()
            .and_then(|r| r.exceptions.iter().find(|o| o.planned == planned))
            .cloned()
            .unwrap_or_else(|| Occurrence::planned(planned))
    }

    /// Store a week's changes; a week back to plain is forgotten.
    pub fn set_occurrence(&mut self, occurrence: Occurrence) {
        if let Some(repeat) = &mut self.repeat {
            repeat
                .exceptions
                .retain(|o| o.planned != occurrence.planned);
            if !occurrence.is_plain() {
                repeat.exceptions.push(occurrence);
                repeat.exceptions.sort_by_key(|o| o.planned);
            }
        }
    }

    /// The meeting with its first date moved to `date`. A repeating
    /// meeting's weeks keep what was recorded for them (held, cancelled,
    /// moved, notes): on a new weekday they move with the meeting, by the
    /// fewest days; moved by whole weeks, they stay on their dates.
    pub fn with_start(&self, date: NaiveDate) -> Meeting {
        let mut m = self.clone();
        if let (Some(old), Some(r)) = (self.date, &mut m.repeat) {
            let period = 7 * i64::from(r.every_weeks.max(1));
            let delta = (date - old).num_days();
            let shift = Duration::days(delta - (delta + period / 2 - 1).div_euclid(period) * period);
            for o in &mut r.exceptions {
                o.planned += shift;
                if o.moved_to == Some(o.planned) {
                    o.moved_to = None;
                }
            }
        }
        m.date = Some(date);
        m
    }

    /// For each recorded week of a repeating meeting, whether it is one of
    /// the meeting's weeks (and so shown).
    fn records_shown(&self, settings: &Settings, span: Span) -> Vec<bool> {
        let Some(r) = &self.repeat else { return Vec::new() };
        let weeks: HashSet<NaiveDate> = self.occurrences(settings, span).iter().map(|o| o.planned).collect();
        r.exceptions.iter().map(|o| weeks.contains(&o.planned)).collect()
    }

    /// Which recorded weeks, shown now, `changed` would no longer have.
    /// `changed` is this meeting planned differently (another first date
    /// from [`Meeting::with_start`], interval or end), so its recorded weeks
    /// are these, in the same order.
    fn lost_in(&self, changed: &Meeting, settings: &Settings, span: Span) -> Vec<bool> {
        let after = changed.records_shown(settings, span);
        self.records_shown(settings, span)
            .into_iter()
            .enumerate()
            .map(|(i, shown)| shown && !after.get(i).copied().unwrap_or(false))
            .collect()
    }

    /// The weeks with something recorded that planning the meeting as
    /// `changed` would lose, as they are now.
    pub fn records_lost(&self, changed: &Meeting, settings: &Settings, span: Span) -> Vec<Occurrence> {
        let Some(r) = &self.repeat else { return Vec::new() };
        r.exceptions
            .iter()
            .zip(self.lost_in(changed, settings, span))
            .filter(|(_, lost)| *lost)
            .map(|(o, _)| o.clone())
            .collect()
    }

    /// Plan the meeting as `changed`, deleting the records of the weeks it
    /// no longer has (see [`Meeting::records_lost`]).
    pub fn replan(&mut self, mut changed: Meeting, settings: &Settings, span: Span) {
        let lost = self.lost_in(&changed, settings, span);
        if let Some(r) = &mut changed.repeat {
            let mut i = 0;
            r.exceptions.retain(|o| {
                let keep = !lost.get(i).copied().unwrap_or(false) && !o.is_plain();
                i += 1;
                keep
            });
            r.exceptions.sort_by_key(|o| o.planned);
        }
        *self = changed;
    }

    /// The meeting as a single one: its first week, with what was recorded
    /// for that week. The other weeks' records are lost.
    pub fn without_repeat(&self) -> Meeting {
        let mut m = self.clone();
        m.repeat = None;
        if let (Some(start), Some(_)) = (self.date, &self.repeat) {
            let first = self.occurrence(start);
            m.date = Some(first.date());
            m.time = first.time.or(self.time);
            m.held = first.held;
            let notes = first.notes.trim();
            if !notes.is_empty() {
                m.notes = match m.notes.trim_end() {
                    "" => notes.to_string(),
                    own => format!("{own}\n\n{notes}"),
                };
            }
        }
        m
    }

    /// The weeks with something recorded, other than the first, which
    /// [`Meeting::without_repeat`] loses.
    pub fn records_lost_without_repeat(&self) -> Vec<Occurrence> {
        self.repeat
            .iter()
            .flat_map(|r| &r.exceptions)
            .filter(|o| Some(o.planned) != self.date)
            .cloned()
            .collect()
    }

    /// Nothing has been filled in since it was added.
    pub fn is_blank(&self) -> bool {
        *self == Meeting { id: self.id, ..Default::default() }
    }
}

pub fn visit_uid(student_id: Uuid, index: usize) -> String {
    format!("visit{}-{student_id}", index + 1)
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct CwStatus {
    pub submitted: bool,
    pub submitted_on: Option<NaiveDate>,
    pub deadline_override: Option<NaiveDate>,
    pub notes: String,
    /// Marks as typed in (e.g. "68"): first marker (me) and second marker
    /// (for SUST students, the SUST supervisor), and the agreed mark.
    pub mark_1: String,
    pub mark_2: String,
    pub agreed_mark: String,
    /// SUST students: the SUST supervisor has sent their marks.
    pub marks_received: bool,
    /// The agreed mark was filled in as the average and is still to be confirmed.
    pub agreed_unconfirmed: bool,
}

/// How far (as a share of marker 1's mark, the supervisor's) marker 2's
/// mark may be for the two to be averaged; further away, the markers agree
/// the mark themselves.
pub const MARK_TOLERANCE: f64 = 0.10;

/// A mark typed as "68", "68%" or "67.5".
fn parse_mark(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('%').trim().parse().ok().filter(|m: &f64| m.is_finite())
}

/// A mark as text: "68", or "67.5" with a half.
pub fn fmt_mark(mark: f64) -> String {
    let rounded = (mark * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 { format!("{rounded:.0}") } else { format!("{rounded:.1}") }
}

impl CwStatus {
    /// The mark that counts: the agreed mark when both mark, otherwise the
    /// one marker's.
    pub fn final_mark(&self, markers: Markers) -> Option<f64> {
        parse_mark(match markers {
            Markers::Both => &self.agreed_mark,
            Markers::Supervisor => &self.mark_1,
            Markers::Second => &self.mark_2,
        })
    }

    /// Marked, and agreed when both mark: nothing left to do.
    pub fn marked(&self, markers: Markers) -> bool {
        self.final_mark(markers).is_some() && !(markers == Markers::Both && self.agreed_unconfirmed)
    }

    /// Whether a marker has put down their mark: marker 1 (the supervisor)
    /// or marker 2. Anything typed counts, such as "absent".
    pub fn has_mark(&self, first: bool) -> bool {
        let mark = if first { &self.mark_1 } else { &self.mark_2 };
        !mark.trim().is_empty()
    }

    /// Both markers' marks, when both are numbers.
    pub fn marks(&self) -> Option<(f64, f64)> {
        Some((parse_mark(&self.mark_1)?, parse_mark(&self.mark_2)?))
    }

    /// How far marker 2's mark is from marker 1's, as a percentage of
    /// marker 1's, when that is more than `MARK_TOLERANCE`.
    pub fn marks_apart(&self) -> Option<f64> {
        let (first, second) = self.marks()?;
        let gap = (second - first).abs();
        if gap <= MARK_TOLERANCE * first.abs() + 1e-9 {
            return None;
        }
        Some(if first == 0.0 { 100.0 } else { gap / first.abs() * 100.0 })
    }

    /// After a marker's mark changes: marker 2's mark within
    /// `MARK_TOLERANCE` of marker 1's gives their average as the agreed
    /// mark, to be confirmed. A mark typed
    /// in by hand is kept; a suggestion that no longer applies is removed.
    pub fn suggest_agreed(&mut self) {
        if !self.agreed_unconfirmed && !self.agreed_mark.trim().is_empty() {
            return;
        }
        match self.marks().filter(|_| self.marks_apart().is_none()) {
            Some((a, b)) => {
                self.agreed_mark = fmt_mark((a + b) / 2.0);
                self.agreed_unconfirmed = true;
            }
            None => {
                self.agreed_mark.clear();
                self.agreed_unconfirmed = false;
            }
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct FypRecord {
    /// `Programme::id`; older files called this `kind`.
    #[serde(alias = "kind")]
    pub programme: String,
    pub project_title: String,
    pub initial_contact: bool,
    pub initial_contact_on: Option<NaiveDate>,
    /// SUST students: their reply to the first contact.
    pub reply: ReplyStatus,
    pub replied_on: Option<NaiveDate>,
    pub meetings: Vec<Meeting>,
    /// Keyed by `CourseworkTemplate::id`.
    pub coursework: HashMap<Uuid, CwStatus>,
    /// Second marker, or the SUST supervisor for SUST students.
    pub second_marker_name: String,
    pub second_marker_email: String,
    /// The student's own SUST email, when known.
    pub sust_email: String,
    /// Where their poster is at the poster session.
    pub poster_number: String,
}

impl Default for FypRecord {
    fn default() -> Self {
        Self {
            programme: "BEng".into(),
            project_title: String::new(),
            initial_contact: false,
            initial_contact_on: None,
            reply: ReplyStatus::default(),
            replied_on: None,
            meetings: Vec::new(),
            coursework: HashMap::new(),
            second_marker_name: String::new(),
            second_marker_email: String::new(),
            sust_email: String::new(),
            poster_number: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Visit {
    pub mode: VisitMode,
    pub request_sent: Option<NaiveDate>,
    pub response: ReplyStatus,
    pub responded_on: Option<NaiveDate>,
    pub date: Option<NaiveDate>,
    pub time: Option<NaiveTime>,
    pub line_manager_attending: TriState,
    pub completed: bool,
    pub notes: String,
    /// My mark for the visit, as typed in.
    pub mark: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct PlacementRecord {
    pub company: String,
    pub professional_email: String,
    pub line_manager_name: String,
    pub line_manager_email: String,
    pub visits: [Visit; 2],
    pub second_marker_name: String,
    pub second_marker_email: String,
    /// Whether they are enrolled on the placement module.
    pub enrolled: TriState,
    /// Which placement module (`Module::id`), when there is more than one.
    pub module: Option<Uuid>,
}

impl PlacementRecord {
    /// The placement module they should be on: the one chosen, or the only one there is.
    pub fn placement_module<'a>(&self, settings: &'a Settings) -> Option<&'a Module> {
        let mut modules = settings.placement_modules();
        match self.module.and_then(|id| settings.placement_modules().find(|m| m.id == id)) {
            Some(module) => Some(module),
            None => modules.next().filter(|_| modules.next().is_none()),
        }
    }
}

impl Default for PlacementRecord {
    fn default() -> Self {
        Self {
            company: String::new(),
            professional_email: String::new(),
            line_manager_name: String::new(),
            line_manager_email: String::new(),
            visits: [
                Visit::default(),
                Visit {
                    mode: VisitMode::FaceToFace,
                    ..Default::default()
                },
            ],
            second_marker_name: String::new(),
            second_marker_email: String::new(),
            enrolled: TriState::Unknown,
            module: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Marking students I don't supervise
// ---------------------------------------------------------------------------

/// What I mark of a student who isn't mine.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MarkingKind {
    /// A BEng or MEng final-year project: as second marker, the poster and
    /// the dissertation.
    #[default]
    Project,
    /// An MSc dissertation, as second marker.
    Msc,
    /// The final placement report, marked by me alone.
    Placement,
}

impl MarkingKind {
    pub const ALL: [MarkingKind; 3] = [MarkingKind::Project, MarkingKind::Msc, MarkingKind::Placement];

    /// The sidebar list.
    pub fn label(self) -> &'static str {
        match self {
            MarkingKind::Project => "Final-year projects",
            MarkingKind::Msc => "MSc dissertations",
            MarkingKind::Placement => "Placement reports",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            MarkingKind::Project => "Project",
            MarkingKind::Msc => "MSc",
            MarkingKind::Placement => "Placement report",
        }
    }

    /// Who the student's own member of staff is.
    pub fn staff(self) -> &'static str {
        match self {
            MarkingKind::Project | MarkingKind::Msc => "Supervisor",
            MarkingKind::Placement => "Academic visitor",
        }
    }

    /// The one piece of work marked, for an MSc student or a placement
    /// report: its title, and who marks it. A project's are the courseworks
    /// of its modules.
    pub fn report(self) -> Option<(&'static str, Markers)> {
        match self {
            MarkingKind::Project => None,
            MarkingKind::Msc => Some(("Dissertation", Markers::Both)),
            MarkingKind::Placement => Some(("Final report", Markers::Second)),
        }
    }
}

/// A student I mark the work of, without supervising them. Marks are kept
/// as for my own students: `mark_1` is the supervisor's, `mark_2` mine.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct MarkingRecord {
    pub kind: MarkingKind,
    /// Projects: `Programme::id` (BEng, MEng…), whose modules give the
    /// courseworks a second marker marks.
    pub programme: String,
    /// The student's supervisor, or academic visitor for a placement.
    pub supervisor_name: String,
    pub supervisor_email: String,
    /// Project or dissertation title.
    pub title: String,
    /// Placement reports: the company.
    pub company: String,
    /// Where their poster is at the poster session.
    pub poster_number: String,
    /// Projects: keyed by `CourseworkTemplate::id`.
    pub coursework: HashMap<Uuid, CwStatus>,
    /// MSc dissertation or placement report.
    pub report: CwStatus,
    /// When marks for the MSc dissertation or placement report are due,
    /// when it differs from the date in Settings.
    pub mark_by: Option<NaiveDate>,
    /// MSc dissertation or placement report: the student was given this
    /// many more days to submit, which moves the marks on by as many.
    /// (A project's extensions are the new deadlines of its courseworks.)
    pub extension_days: u32,
}

impl MarkingRecord {
    /// When marks for the MSc dissertation or placement report are due,
    /// moved on by any extension.
    pub fn report_mark_by(&self, settings: &Settings) -> Option<NaiveDate> {
        let by = self.mark_by.or_else(|| settings.report_mark_by(self.kind))?;
        by.checked_add_signed(Duration::days(i64::from(self.extension_days)))
    }

    /// What there is to mark, and whether it is done: (done, all).
    pub fn progress(&self, settings: &Settings) -> (usize, usize) {
        if let Some((_, markers)) = self.kind.report() {
            return (usize::from(self.report.marked(markers)), 1);
        }
        let items = settings.second_marked(&self.programme);
        let done = items
            .iter()
            .filter(|(_, cw)| self.coursework.get(&cw.id).is_some_and(|st| st.marked(cw.markers)))
            .count();
        (done, items.len())
    }

    /// A mark to agree with the supervisor: too far apart, or an average
    /// still to confirm.
    pub fn to_agree(&self, settings: &Settings) -> bool {
        let open = |st: &CwStatus| st.marks_apart().is_some() || st.agreed_unconfirmed;
        match self.kind.report() {
            Some((_, Markers::Both)) => open(&self.report),
            Some(_) => false,
            None => settings
                .second_marked(&self.programme)
                .iter()
                .any(|(_, cw)| cw.markers == Markers::Both && self.coursework.get(&cw.id).is_some_and(open)),
        }
    }

    /// The poster number as a number, for walking the poster session in order.
    pub fn poster_order(&self) -> Option<u32> {
        self.poster_number.trim().trim_start_matches('#').trim().parse().ok()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct SemesterContact {
    pub contacted_on: Option<NaiveDate>,
    pub reply: ReplyStatus,
    pub replied_on: Option<NaiveDate>,
    /// First entry is the semester meeting; the rest are follow-ons.
    pub meetings: Vec<Meeting>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct AdviseeRecord {
    pub year: Option<StudyYear>,
    pub s1: SemesterContact,
    pub s2: SemesterContact,
}

/// The year of study of a local advisee.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum StudyYear {
    First,
    Second,
    Fourth,
}

impl StudyYear {
    pub const ALL: [StudyYear; 3] = [StudyYear::First, StudyYear::Second, StudyYear::Fourth];

    pub fn label(self) -> &'static str {
        match self {
            StudyYear::First => "1st",
            StudyYear::Second => "2nd",
            StudyYear::Fourth => "4th",
        }
    }
}

// ---------------------------------------------------------------------------
// Modules carried from the previous semester
// ---------------------------------------------------------------------------

/// What is known about a student's modules from the previous semester.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ModulesCheck {
    #[default]
    NotChecked,
    AllPassed,
    Pending,
}

/// The part of a module that was failed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FailedComponent {
    /// Coursework.
    #[default]
    Cw,
    /// Exam.
    Ex,
    /// Both.
    CwEx,
}

impl FailedComponent {
    pub const ALL: [FailedComponent; 3] = [FailedComponent::Cw, FailedComponent::Ex, FailedComponent::CwEx];

    pub fn label(self) -> &'static str {
        match self {
            FailedComponent::Cw => "CW",
            FailedComponent::Ex => "EX",
            FailedComponent::CwEx => "CW+EX",
        }
    }

    pub fn has_cw(self) -> bool {
        self != FailedComponent::Ex
    }

    pub fn has_ex(self) -> bool {
        self != FailedComponent::Cw
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct FailedModule {
    pub code: String,
    pub name: String,
    pub component: FailedComponent,
    pub cw_mark: String,
    pub ex_mark: String,
    /// Semester 2: talked over with them while they were my advisee.
    pub discussed: bool,
}

impl FailedModule {
    /// Nothing typed in or ticked, so it can go without losing anything.
    pub fn is_blank(&self) -> bool {
        !self.discussed && [&self.code, &self.name, &self.cw_mark, &self.ex_mark].iter().all(|t| t.trim().is_empty())
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct SemesterModules {
    pub check: ModulesCheck,
    pub failed: Vec<FailedModule>,
}

impl SemesterModules {
    /// How many modules are being carried, once any are recorded as pending.
    pub fn pending(&self) -> usize {
        if self.check == ModulesCheck::Pending { self.failed.len() } else { 0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct PendingModules {
    pub s1: SemesterModules,
    pub s2: SemesterModules,
}

/// Who a student needs to talk to about the modules they are carrying.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Escalation {
    Advisor,
    CourseDirector,
    HeadOfSchool,
}

impl Escalation {
    pub fn label(self) -> &'static str {
        match self {
            Escalation::Advisor => "their advisor",
            Escalation::CourseDirector => "the course director",
            Escalation::HeadOfSchool => "the Head of School",
        }
    }
}

// ---------------------------------------------------------------------------
// PhD / research students
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ResearchStatus {
    #[default]
    Registered,
    Suspended,
    WritingUp,
    Submitted,
    Awarded,
    Withdrawn,
}

impl ResearchStatus {
    pub const ALL: [ResearchStatus; 6] = [
        ResearchStatus::Registered,
        ResearchStatus::Suspended,
        ResearchStatus::WritingUp,
        ResearchStatus::Submitted,
        ResearchStatus::Awarded,
        ResearchStatus::Withdrawn,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ResearchStatus::Registered => "Registered",
            ResearchStatus::Suspended => "Suspended",
            ResearchStatus::WritingUp => "Writing up",
            ResearchStatus::Submitted => "Submitted",
            ResearchStatus::Awarded => "Awarded",
            ResearchStatus::Withdrawn => "Withdrawn",
        }
    }

    /// Still working towards the degree, so deadlines and visas matter.
    pub fn active(self) -> bool {
        !matches!(self, ResearchStatus::Awarded | ResearchStatus::Withdrawn)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum StudyMode {
    #[default]
    FullTime,
    PartTime,
}

impl StudyMode {
    pub fn label(self) -> &'static str {
        match self {
            StudyMode::FullTime => "Full time",
            StudyMode::PartTime => "Part time",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ResearchDegree {
    #[default]
    PhD,
    MPhil,
    ProfDoc,
    MRes,
    MSc,
}

impl ResearchDegree {
    pub const ALL: [ResearchDegree; 5] = [
        ResearchDegree::PhD,
        ResearchDegree::MSc,
        ResearchDegree::MPhil,
        ResearchDegree::ProfDoc,
        ResearchDegree::MRes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ResearchDegree::PhD => "PhD",
            ResearchDegree::MPhil => "MPhil",
            ResearchDegree::ProfDoc => "Professional doctorate",
            ResearchDegree::MRes => "MRes",
            ResearchDegree::MSc => "MSc",
        }
    }

    /// For event titles, e.g. "MSc supervision".
    pub fn short(self) -> &'static str {
        match self {
            ResearchDegree::ProfDoc => "Prof Doc",
            other => other.label(),
        }
    }

    /// Master's degrees are listed under MSc, the others under PhD.
    pub fn masters(self) -> bool {
        matches!(self, ResearchDegree::MSc | ResearchDegree::MRes)
    }
}

/// The research lists in the sidebar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResearchGroup {
    Phd,
    PhdExternal,
    Msc,
    MscExternal,
}

impl ResearchGroup {
    pub const ALL: [ResearchGroup; 4] = [
        ResearchGroup::Phd,
        ResearchGroup::PhdExternal,
        ResearchGroup::Msc,
        ResearchGroup::MscExternal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ResearchGroup::Phd => "PhD",
            ResearchGroup::PhdExternal => "PhD External",
            ResearchGroup::Msc => "MSc",
            ResearchGroup::MscExternal => "MSc External",
        }
    }

    pub fn external(self) -> bool {
        matches!(self, ResearchGroup::PhdExternal | ResearchGroup::MscExternal)
    }

    /// A new record for this list. External students start without the
    /// university's standard assessments.
    pub fn new_record(self) -> PhdRecord {
        let degree = match self {
            ResearchGroup::Phd | ResearchGroup::PhdExternal => ResearchDegree::PhD,
            ResearchGroup::Msc | ResearchGroup::MscExternal => ResearchDegree::MSc,
        };
        PhdRecord {
            degree,
            external: self.external(),
            skip_standard: self.external(),
            ..Default::default()
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FeeStatus {
    #[default]
    National,
    Overseas,
}

impl FeeStatus {
    pub fn label(self) -> &'static str {
        match self {
            FeeStatus::National => "National",
            FeeStatus::Overseas => "Overseas",
        }
    }
}

/// UK immigration routes a research student may hold.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum VisaType {
    #[default]
    NotRequired,
    Student,
    Graduate,
    SkilledWorker,
    GlobalTalent,
    Dependant,
    EuSettlement,
    Other,
}

impl VisaType {
    pub const ALL: [VisaType; 8] = [
        VisaType::NotRequired,
        VisaType::Student,
        VisaType::Graduate,
        VisaType::SkilledWorker,
        VisaType::GlobalTalent,
        VisaType::Dependant,
        VisaType::EuSettlement,
        VisaType::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VisaType::NotRequired => "Not required",
            VisaType::Student => "Student (Tier 4)",
            VisaType::Graduate => "Graduate",
            VisaType::SkilledWorker => "Skilled Worker",
            VisaType::GlobalTalent => "Global Talent",
            VisaType::Dependant => "Dependant",
            VisaType::EuSettlement => "EU Settlement Scheme",
            VisaType::Other => "Other",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Funder {
    #[default]
    NotSet,
    DfeQr,
    Dfe,
    Vcrs,
    MarieCurie,
    Erasmus,
    SelfFunded,
    Other,
}

impl Funder {
    pub const ALL: [Funder; 8] = [
        Funder::NotSet,
        Funder::DfeQr,
        Funder::Dfe,
        Funder::Vcrs,
        Funder::MarieCurie,
        Funder::Erasmus,
        Funder::SelfFunded,
        Funder::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Funder::NotSet => "—",
            Funder::DfeQr => "DfE QR",
            Funder::Dfe => "DfE",
            Funder::Vcrs => "VCRS",
            Funder::MarieCurie => "Marie Curie",
            Funder::Erasmus => "Erasmus",
            Funder::SelfFunded => "Self-funded",
            Funder::Other => "Other",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum VivaOutcome {
    #[default]
    Pending,
    Pass,
    MinorCorrections,
    MajorCorrections,
    Resubmit,
    MPhil,
    Fail,
}

impl VivaOutcome {
    pub const ALL: [VivaOutcome; 7] = [
        VivaOutcome::Pending,
        VivaOutcome::Pass,
        VivaOutcome::MinorCorrections,
        VivaOutcome::MajorCorrections,
        VivaOutcome::Resubmit,
        VivaOutcome::MPhil,
        VivaOutcome::Fail,
    ];

    pub fn label(self) -> &'static str {
        match self {
            VivaOutcome::Pending => "Not yet known",
            VivaOutcome::Pass => "Pass, no corrections",
            VivaOutcome::MinorCorrections => "Minor corrections",
            VivaOutcome::MajorCorrections => "Major corrections",
            VivaOutcome::Resubmit => "Revise and resubmit",
            VivaOutcome::MPhil => "Award of MPhil",
            VivaOutcome::Fail => "Fail",
        }
    }
}

/// A deadline from the university system, typed in, and when it was met.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Milestone {
    pub deadline: Option<NaiveDate>,
    pub done: bool,
    pub done_on: Option<NaiveDate>,
    /// The reminder was put off until this day ("Remind me later").
    pub remind_from: Option<NaiveDate>,
}

impl Milestone {
    /// The reminder date: `lead` before the deadline, or later if the
    /// reminder was put off.
    pub fn reminder(&self, lead: Lead) -> Option<NaiveDate> {
        let usual = lead.before(self.deadline?)?;
        Some(self.remind_from.map_or(usual, |later| later.max(usual)))
    }
}

/// When a reminder that is up (`today`) for a deadline `due` can be put off
/// to: a while from now, or a few weeks before the deadline. Only days
/// after today and before the deadline, earliest first.
pub fn later_choices(today: NaiveDate, due: NaiveDate) -> Vec<(String, NaiveDate)> {
    let mut out: Vec<(String, NaiveDate)> = Vec::new();
    let mut add = |label: String, date: Option<NaiveDate>| {
        if let Some(date) = date.filter(|d| *d > today && *d < due)
            && !out.iter().any(|(_, d)| *d == date)
        {
            out.push((label, date));
        }
    };
    add("In 1 week".into(), today.checked_add_signed(Duration::weeks(1)));
    add("In 2 weeks".into(), today.checked_add_signed(Duration::weeks(2)));
    add("In 1 month".into(), today.checked_add_months(Months::new(1)));
    add("In 2 months".into(), today.checked_add_months(Months::new(2)));
    add("In 3 months".into(), today.checked_add_months(Months::new(3)));
    for weeks in [6, 4, 3, 2, 1] {
        let label = if weeks == 1 { "1 week before the deadline".to_string() } else { format!("{weeks} weeks before the deadline") };
        add(label, due.checked_sub_signed(Duration::weeks(weeks)));
    }
    out.sort_by_key(|(_, d)| *d);
    out
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LeadUnit {
    Days,
    #[default]
    Weeks,
    Months,
}

impl LeadUnit {
    pub const ALL: [LeadUnit; 3] = [LeadUnit::Days, LeadUnit::Weeks, LeadUnit::Months];

    pub fn label(self) -> &'static str {
        match self {
            LeadUnit::Days => "days",
            LeadUnit::Weeks => "weeks",
            LeadUnit::Months => "months",
        }
    }
}

/// How long before a deadline its reminder falls; 0 means no reminder.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(default)]
pub struct Lead {
    pub amount: u32,
    pub unit: LeadUnit,
}

impl Default for Lead {
    fn default() -> Self {
        Self {
            amount: 2,
            unit: LeadUnit::Weeks,
        }
    }
}

impl Lead {
    pub fn months(amount: u32) -> Self {
        Self {
            amount,
            unit: LeadUnit::Months,
        }
    }

    pub fn weeks(amount: u32) -> Self {
        Self {
            amount,
            unit: LeadUnit::Weeks,
        }
    }

    pub fn before(self, date: NaiveDate) -> Option<NaiveDate> {
        match (self.amount, self.unit) {
            (0, _) => None,
            (n, LeadUnit::Days) => date.checked_sub_signed(Duration::days(i64::from(n))),
            (n, LeadUnit::Weeks) => date.checked_sub_signed(Duration::weeks(i64::from(n))),
            (n, LeadUnit::Months) => date.checked_sub_months(Months::new(n)),
        }
    }
}

/// A deadline added by hand (e.g. from another university), with its own reminder.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct CustomStep {
    pub id: Uuid,
    pub title: String,
    pub milestone: Milestone,
    pub remind: Lead,
}

impl Default for CustomStep {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            title: String::new(),
            milestone: Milestone::default(),
            remind: Lead::default(),
        }
    }
}

impl CustomStep {
    /// A new reminder of a student's: shown a week before, counted in days.
    pub fn reminder() -> Self {
        Self {
            remind: Lead {
                amount: 7,
                unit: LeadUnit::Days,
            },
            ..Default::default()
        }
    }

    /// How "Later" on the dashboard finds a student's reminder.
    pub fn reminder_key(&self) -> String {
        format!("reminder-{}", self.id)
    }

    /// When a student's reminder goes under Needs attention: its lead in
    /// days before the date (0 is the day itself), or later if it was put off.
    pub fn shows_from(&self) -> Option<NaiveDate> {
        let due = self.milestone.deadline?;
        let usual = self.remind.before(due).unwrap_or(due);
        Some(self.milestone.remind_from.map_or(usual, |later| later.max(usual)))
    }

    /// The name of a student's reminder, or "Reminder" if it has none.
    pub fn reminder_title(&self) -> &str {
        match self.title.trim() {
            "" => "Reminder",
            title => title,
        }
    }
}

/// One dated step of a research degree, for events, reminders and editing
/// (change a copy, then write it back with `PhdRecord::milestone_mut`).
pub struct PhdStep {
    /// Stable part of the event UID.
    pub key: String,
    /// E.g. "Initial assessment".
    pub label: String,
    pub milestone: Milestone,
    /// How long before the deadline the reminder falls.
    pub lead: Lead,
}

// ---------------------------------------------------------------------------
// Brazilian programmes (external MSc and PhD students)
// ---------------------------------------------------------------------------

/// Stricto sensu levels of a Brazilian postgraduate programme.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum BrLevel {
    #[default]
    AcademicMasters,
    ProfessionalMasters,
    AcademicDoctorate,
    ProfessionalDoctorate,
}

impl BrLevel {
    pub const ALL: [BrLevel; 4] = [
        BrLevel::AcademicMasters,
        BrLevel::ProfessionalMasters,
        BrLevel::AcademicDoctorate,
        BrLevel::ProfessionalDoctorate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BrLevel::AcademicMasters => "Academic master's",
            BrLevel::ProfessionalMasters => "Professional master's",
            BrLevel::AcademicDoctorate => "Academic doctorate",
            BrLevel::ProfessionalDoctorate => "Professional doctorate",
        }
    }

    /// The name used in Brazil, as a hint.
    pub fn portuguese(self) -> &'static str {
        match self {
            BrLevel::AcademicMasters => "Mestrado acadêmico",
            BrLevel::ProfessionalMasters => "Mestrado profissional",
            BrLevel::AcademicDoctorate => "Doutorado acadêmico",
            BrLevel::ProfessionalDoctorate => "Doutorado profissional",
        }
    }

    /// For event titles, e.g. "MSc supervision".
    pub fn short(self) -> &'static str {
        match self {
            BrLevel::AcademicMasters => "MSc",
            BrLevel::ProfessionalMasters => "Prof MSc",
            BrLevel::AcademicDoctorate => "PhD",
            BrLevel::ProfessionalDoctorate => "Prof Doc",
        }
    }

    pub fn masters(self) -> bool {
        matches!(self, BrLevel::AcademicMasters | BrLevel::ProfessionalMasters)
    }

    /// The work that ends the course.
    pub fn work(self) -> &'static str {
        match self {
            BrLevel::AcademicMasters => "dissertation",
            BrLevel::ProfessionalMasters => "final project",
            BrLevel::AcademicDoctorate | BrLevel::ProfessionalDoctorate => "thesis",
        }
    }

    /// The closest degree of this university, which picks the sidebar list.
    pub fn degree(self) -> ResearchDegree {
        match self {
            BrLevel::AcademicMasters | BrLevel::ProfessionalMasters => ResearchDegree::MSc,
            BrLevel::AcademicDoctorate => ResearchDegree::PhD,
            BrLevel::ProfessionalDoctorate => ResearchDegree::ProfDoc,
        }
    }

    pub fn from_degree(degree: ResearchDegree) -> Self {
        match degree {
            ResearchDegree::ProfDoc => BrLevel::ProfessionalDoctorate,
            d if d.masters() => BrLevel::AcademicMasters,
            _ => BrLevel::AcademicDoctorate,
        }
    }

    /// Usual length of a grant in months: up to 24 for a master's and 48 for
    /// a doctorate (CAPES Portaria 76/2010 art. 10, CNPq and most FAPs).
    pub fn typical_grant_months(self) -> u32 {
        if self.masters() { 24 } else { 48 }
    }
}

/// Deadlines of a Brazilian level, in months from enrolment; 0 = doesn't
/// apply. Each programme's regulations (regimento) set its own, so these are
/// only a common starting point and can be changed in Settings.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct BrRule {
    pub level: BrLevel,
    /// Complete the course credits.
    pub credits_months: u32,
    /// Foreign-language proficiency exam.
    pub proficiency_months: u32,
    /// Qualifying exam.
    pub qualification_months: u32,
    pub defence_months: u32,
}

impl Default for BrRule {
    fn default() -> Self {
        Self::default_for(BrLevel::AcademicMasters)
    }
}

impl BrRule {
    pub fn default_for(level: BrLevel) -> Self {
        let (credits, proficiency, qualification, defence) = match level {
            BrLevel::AcademicMasters => (12, 12, 12, 24),
            BrLevel::ProfessionalMasters => (12, 12, 15, 24),
            BrLevel::AcademicDoctorate => (24, 24, 24, 48),
            BrLevel::ProfessionalDoctorate => (24, 24, 30, 48),
        };
        Self {
            level,
            credits_months: credits,
            proficiency_months: proficiency,
            qualification_months: qualification,
            defence_months: defence,
        }
    }
}

pub fn default_br_rules() -> Vec<BrRule> {
    BrLevel::ALL.into_iter().map(BrRule::default_for).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AgencyKind {
    Federal,
    /// A state research foundation (FAP).
    State,
    Other,
}

/// A Brazilian body that funds postgraduate scholarships.
pub struct Agency {
    /// Stored on grants.
    pub id: &'static str,
    pub name: &'static str,
    pub kind: AgencyKind,
    /// State (UF) of a FAP.
    pub uf: &'static str,
}

const fn agency(id: &'static str, name: &'static str, kind: AgencyKind, uf: &'static str) -> Agency {
    Agency { id, name, kind, uf }
}

/// Federal agencies, the 27 state research foundations (FAPs, one per
/// state, as listed by CONFAP) and other sources.
pub const AGENCIES: &[Agency] = &[
    agency("CNPq", "National Council for Scientific and Technological Development", AgencyKind::Federal, ""),
    agency("CAPES", "Coordination for the Improvement of Higher Education Personnel", AgencyKind::Federal, ""),
    agency("FINEP", "Funding Authority for Studies and Projects", AgencyKind::Federal, ""),
    agency("ANP", "National Petroleum Agency – PRH-ANP human resources programme", AgencyKind::Federal, ""),
    agency("FAPAC", "Acre Research Foundation", AgencyKind::State, "AC"),
    agency("FAPEAL", "Alagoas State Research Foundation", AgencyKind::State, "AL"),
    agency("FAPEAP", "Amapá Research Foundation", AgencyKind::State, "AP"),
    agency("FAPEAM", "Amazonas State Research Foundation", AgencyKind::State, "AM"),
    agency("FAPESB", "Bahia State Research Foundation", AgencyKind::State, "BA"),
    agency("FUNCAP", "Ceará Foundation for Scientific and Technological Development", AgencyKind::State, "CE"),
    agency("FAPDF", "Federal District Research Foundation", AgencyKind::State, "DF"),
    agency("FAPES", "Espírito Santo Research and Innovation Foundation", AgencyKind::State, "ES"),
    agency("FAPEG", "Goiás State Research Foundation", AgencyKind::State, "GO"),
    agency("FAPEMA", "Maranhão Foundation for Research and Scientific Development", AgencyKind::State, "MA"),
    agency("FAPEMAT", "Mato Grosso State Research Foundation", AgencyKind::State, "MT"),
    agency("FUNDECT", "Mato Grosso do Sul Foundation for Education, Science and Technology", AgencyKind::State, "MS"),
    agency("FAPEMIG", "Minas Gerais State Research Foundation", AgencyKind::State, "MG"),
    agency("FAPESPA", "Amazon Research Foundation of Pará", AgencyKind::State, "PA"),
    agency("FAPESQ", "Paraíba State Research Foundation", AgencyKind::State, "PB"),
    agency("Araucária", "Araucária Foundation (Paraná)", AgencyKind::State, "PR"),
    agency("FACEPE", "Pernambuco Science and Technology Foundation", AgencyKind::State, "PE"),
    agency("FAPEPI", "Piauí State Research Foundation", AgencyKind::State, "PI"),
    agency("FAPERJ", "Carlos Chagas Filho Research Foundation of Rio de Janeiro", AgencyKind::State, "RJ"),
    agency("FAPERN", "Rio Grande do Norte State Research Foundation", AgencyKind::State, "RN"),
    agency("FAPERGS", "Rio Grande do Sul State Research Foundation", AgencyKind::State, "RS"),
    agency("FAPERO", "Rondônia Research Foundation", AgencyKind::State, "RO"),
    agency("FAPERR", "Roraima State Research Foundation", AgencyKind::State, "RR"),
    agency("FAPESC", "Santa Catarina Research and Innovation Foundation", AgencyKind::State, "SC"),
    agency("FAPESP", "São Paulo Research Foundation", AgencyKind::State, "SP"),
    agency("FAPITEC", "Sergipe Foundation for Research and Technological Innovation", AgencyKind::State, "SE"),
    agency("FAPT", "Tocantins Research Foundation", AgencyKind::State, "TO"),
    agency("Institutional", "A grant from the student's own university", AgencyKind::Other, ""),
    agency("Company", "Company or partnership agreement", AgencyKind::Other, ""),
    agency("Other", "Other source", AgencyKind::Other, ""),
];

pub fn agency_by_id(id: &str) -> Option<&'static Agency> {
    AGENCIES.iter().find(|a| a.id == id)
}

/// "thesis" → "Thesis".
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Why a grant or the course deadlines were extended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ExtensionReason {
    #[default]
    None,
    /// Birth, adoption or guardianship (Lei 13.536/2017, amended by Lei 14.925/2024).
    Parental,
    Health,
    /// Decided by the programme's board (colegiado).
    Board,
    Other,
}

impl ExtensionReason {
    pub const ALL: [ExtensionReason; 5] = [
        ExtensionReason::None,
        ExtensionReason::Parental,
        ExtensionReason::Health,
        ExtensionReason::Board,
        ExtensionReason::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExtensionReason::None => "—",
            ExtensionReason::Parental => "Parental leave",
            ExtensionReason::Health => "Health",
            ExtensionReason::Board => "Programme board decision",
            ExtensionReason::Other => "Other reason",
        }
    }

    /// A hint on how long the extension may be.
    pub fn hint(self) -> &'static str {
        match self {
            ExtensionReason::Parental => {
                "In Brazil, Law 14,925/2024 allows grants to be extended by up to 180 days (6 months) for childbirth, adoption or guardianship."
            }
            ExtensionReason::Health => {
                "In Brazil, at CAPES (Portaria 76/2010), a suspension for serious illness, childbirth or breastfeeding lasts up to 6 months and doesn't count towards the grant period."
            }
            _ => "",
        }
    }
}

/// A Brazilian scholarship (bolsa): who pays, which scheme, and for how long.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Grant {
    /// `Agency::id`; empty when there is no grant.
    pub agency: String,
    /// Name of the source when `agency` is "Other".
    pub agency_other: String,
    /// E.g. "Demanda Social", "PROEX", "GM", "GD".
    pub modality: String,
    /// Process number at the agency.
    pub process: String,
    pub start: Option<NaiveDate>,
    /// Planned length in months; 0 = not set.
    pub months: u32,
    /// Months added by an extension.
    pub extension_months: u32,
    pub extension_reason: ExtensionReason,
    /// The last day, typed in when it differs from the calculated one.
    pub end_override: Option<NaiveDate>,
}

impl Grant {
    pub fn active(&self) -> bool {
        !self.agency.is_empty()
    }

    /// Start + months + extension, minus a day. Without a start of its own
    /// the grant starts with the project (`project_start`).
    pub fn calculated_end(&self, project_start: Option<NaiveDate>) -> Option<NaiveDate> {
        if !self.active() || self.months == 0 {
            return None;
        }
        self.start
            .or(project_start)?
            .checked_add_months(Months::new(self.months + self.extension_months))?
            .pred_opt()
    }

    /// Last day of the grant: the one typed in, or the calculated one.
    pub fn end_from(&self, project_start: Option<NaiveDate>) -> Option<NaiveDate> {
        if !self.active() {
            return None;
        }
        self.end_override.or_else(|| self.calculated_end(project_start))
    }

    /// "CAPES", or the name typed in for another source.
    pub fn agency_label(&self) -> String {
        match self.agency.as_str() {
            "Other" if !self.agency_other.trim().is_empty() => self.agency_other.trim().into(),
            "" => "No grant".into(),
            id => id.into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DefenceOutcome {
    #[default]
    Pending,
    Approved,
    ApprovedWithCorrections,
    Resubmit,
    Failed,
}

impl DefenceOutcome {
    pub const ALL: [DefenceOutcome; 5] = [
        DefenceOutcome::Pending,
        DefenceOutcome::Approved,
        DefenceOutcome::ApprovedWithCorrections,
        DefenceOutcome::Resubmit,
        DefenceOutcome::Failed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            DefenceOutcome::Pending => "Not yet known",
            DefenceOutcome::Approved => "Approved",
            DefenceOutcome::ApprovedWithCorrections => "Approved with corrections",
            DefenceOutcome::Resubmit => "Revise and defend again",
            DefenceOutcome::Failed => "Not approved",
        }
    }

    /// A final version has to be handed in after the defence.
    pub fn corrections(self) -> bool {
        matches!(self, DefenceOutcome::ApprovedWithCorrections | DefenceOutcome::Resubmit)
    }
}

/// What a Brazilian programme adds to a research record: its level, grant,
/// stages and defence. Dates shared with the UK record (start, annual
/// reports, submission, the defence date, final version) stay on `PhdRecord`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct BrazilRecord {
    pub level: BrLevel,
    /// Postgraduate programme (PPG).
    pub programme: String,
    /// Months added to the course deadlines by an extension (prorrogação).
    pub extension_months: u32,
    pub extension_reason: ExtensionReason,
    pub grant: Grant,
    pub credits: Milestone,
    pub proficiency: Milestone,
    pub qualification: Milestone,
    /// The deadline for the defence.
    pub defence_deadline: Milestone,
    /// Examining committee (banca).
    pub committee: String,
    pub outcome: DefenceOutcome,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct PhdRecord {
    pub title: String,
    pub chair: String,
    /// The rest of the supervisory team.
    pub supervisors: String,
    pub status: ResearchStatus,
    pub mode: StudyMode,
    pub degree: ResearchDegree,
    /// Registered at another university (co-supervised from here).
    pub external: bool,
    /// Their university, for external students.
    pub university: String,
    /// An external student on a Brazilian programme: `brazil` then gives
    /// the level, grant, stages and defence.
    pub brazilian: bool,
    pub brazil: BrazilRecord,
    pub fee_status: FeeStatus,
    pub visa: VisaType,
    /// Name of the visa when `visa` is `Other`.
    pub visa_other: String,
    pub visa_start: Option<NaiveDate>,
    pub visa_end: Option<NaiveDate>,
    pub cas_number: String,
    pub funding_source: String,
    pub funder: Funder,
    /// Name of the funder when `funder` is `Other`.
    pub funder_other: String,
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
    pub initial: Milestone,
    pub confirmation: Milestone,
    pub final_assessment: Milestone,
    pub annual_reports: Vec<Milestone>,
    pub examiners: Milestone,
    pub intention: Milestone,
    /// The earliest date the thesis may be submitted.
    pub earliest_submission: Option<NaiveDate>,
    pub submission: Milestone,
    pub viva: Option<NaiveDate>,
    pub viva_time: Option<NaiveTime>,
    pub viva_location: String,
    pub outcome: VivaOutcome,
    pub amendments: Milestone,
    pub awarded_on: Option<NaiveDate>,
    /// Leave out this university's standard assessments (initial,
    /// confirmation, annual reports, …), e.g. for external students.
    pub skip_standard: bool,
    /// Deadlines added by hand.
    pub custom_steps: Vec<CustomStep>,
    pub meetings: Vec<Meeting>,
}

impl PhdRecord {
    /// Every step with a deadline, in the order of the degree, then those
    /// added by hand. Reminder lead times of the standard steps follow the
    /// university system (e.g. 3 months for the initial assessment); for
    /// Brazilian programmes, the stages of a mestrado or doutorado.
    pub fn steps(&self) -> Vec<PhdStep> {
        let step = |key: &str, label: &str, milestone: &Milestone, lead| PhdStep {
            key: key.into(),
            label: label.into(),
            milestone: milestone.clone(),
            lead,
        };
        let annual_reports = self.annual_reports.iter().enumerate().map(|(i, report)| {
            let label = match report.deadline {
                Some(d) => format!("Annual report {}", d.year()),
                None => format!("Annual report {}", i + 1),
            };
            step(&format!("annual{}", i + 1), &label, report, Lead::months(1))
        });
        let mut steps = Vec::new();
        match (self.skip_standard, self.brazilian_programme()) {
            (true, _) => {}
            (false, true) => {
                let br = &self.brazil;
                let work = capitalised(br.level.work());
                steps.extend([
                    step("credits", "Course credits", &br.credits, Lead::months(2)),
                    step("proficiency", "Language proficiency", &br.proficiency, Lead::months(2)),
                    step("qualification", "Qualifying exam", &br.qualification, Lead::months(3)),
                ]);
                steps.extend(annual_reports);
                steps.extend([
                    step("submission", &format!("{work} to the committee"), &self.submission, Lead::months(1)),
                    step("defence", &format!("{work} defence"), &br.defence_deadline, Lead::months(4)),
                ]);
            }
            (false, false) => {
                steps.extend([
                    step("initial", "Initial assessment", &self.initial, Lead::months(3)),
                    step("confirmation", "Confirmation assessment", &self.confirmation, Lead::months(4)),
                    step("final", "Final assessment", &self.final_assessment, Lead::months(7)),
                ]);
                steps.extend(annual_reports);
                steps.extend([
                    step("examiners", "Appoint examiners", &self.examiners, Lead::months(1)),
                    step("intention", "Intention to submit", &self.intention, Lead::months(1)),
                    step("submission", "Thesis submission", &self.submission, Lead::months(1)),
                ]);
            }
        }
        steps.push(if self.brazilian_programme() {
            step("amendments", "Final version", &self.amendments, Lead::weeks(2))
        } else {
            step("amendments", "Amendments", &self.amendments, Lead::months(1))
        });
        steps.extend(self.custom_steps.iter().map(|c| PhdStep {
            key: format!("custom-{}", c.id),
            label: match c.title.trim() {
                "" => "Deadline".into(),
                title => title.into(),
            },
            milestone: c.milestone.clone(),
            lead: c.remind,
        }));
        steps
    }

    /// External and on a Brazilian programme (the box only counts for
    /// external students).
    pub fn brazilian_programme(&self) -> bool {
        self.external && self.brazilian
    }

    /// The Brazilian grant, if the student is on a Brazilian programme and has one.
    pub fn brazilian_grant(&self) -> Option<&Grant> {
        Some(&self.brazil.grant).filter(|g| self.brazilian_programme() && g.active())
    }

    /// Last day of the Brazilian grant, if any; it starts with the project
    /// unless it has a start of its own.
    pub fn grant_end(&self) -> Option<NaiveDate> {
        self.brazilian_grant()?.end_from(self.start)
    }

    /// Which research list the student is shown in.
    pub fn group(&self) -> ResearchGroup {
        let masters = if self.brazilian_programme() {
            self.brazil.level.masters()
        } else {
            self.degree.masters()
        };
        match (masters, self.external) {
            (false, false) => ResearchGroup::Phd,
            (false, true) => ResearchGroup::PhdExternal,
            (true, false) => ResearchGroup::Msc,
            (true, true) => ResearchGroup::MscExternal,
        }
    }

    /// The degree's name, or the Brazilian level.
    pub fn degree_label(&self) -> &'static str {
        if self.brazilian_programme() {
            self.brazil.level.label()
        } else {
            self.degree.label()
        }
    }

    /// For event titles, e.g. "MSc supervision".
    pub fn degree_short(&self) -> &'static str {
        if self.brazilian_programme() {
            self.brazil.level.short()
        } else {
            self.degree.short()
        }
    }

    /// The viva, or the defence, has a result.
    pub fn examined(&self) -> bool {
        if self.brazilian_programme() {
            self.brazil.outcome != DefenceOutcome::Pending
        } else {
            self.outcome != VivaOutcome::Pending
        }
    }

    /// Tick or untick "Brazilian programme". Ticking brings in the standard
    /// stages of the course (external students otherwise start without
    /// any) and a level matching the degree.
    pub fn set_brazilian(&mut self, brazilian: bool) {
        if brazilian == self.brazilian {
            return;
        }
        self.brazilian = brazilian;
        self.skip_standard = !brazilian;
        if brazilian {
            self.brazil.level = BrLevel::from_degree(self.degree);
        }
    }

    pub fn set_br_level(&mut self, level: BrLevel) {
        self.brazil.level = level;
        self.degree = level.degree();
    }

    /// The defence deadline the rules give: enrolment + months of the
    /// level + any extension.
    pub fn br_rule_deadline(&self, rule: &BrRule) -> Option<NaiveDate> {
        (rule.defence_months > 0)
            .then(|| {
                self.start?
                    .checked_add_months(Months::new(rule.defence_months + self.brazil.extension_months))
            })
            .flatten()
    }

    /// Fills the empty Brazilian deadlines from the start (enrolment) and
    /// the rules of the level; dates already set are kept. Annual reports
    /// are added for each full year before the defence deadline.
    pub fn suggest_br(&mut self, rule: &BrRule) {
        let Some(start) = self.start else { return };
        let at = |months: u32| (months > 0).then(|| start.checked_add_months(Months::new(months))).flatten();
        let defence = self.br_rule_deadline(rule);
        let br = &mut self.brazil;
        for (m, months) in [
            (&mut br.credits, rule.credits_months),
            (&mut br.proficiency, rule.proficiency_months),
            (&mut br.qualification, rule.qualification_months),
        ] {
            if m.deadline.is_none() {
                m.deadline = at(months);
            }
        }
        if br.defence_deadline.deadline.is_none() {
            br.defence_deadline.deadline = defence;
        }
        let defence = br.defence_deadline.deadline;
        if self.submission.deadline.is_none() {
            self.submission.deadline = defence.and_then(|d| d.checked_sub_months(Months::new(1)));
        }
        if self.annual_reports.is_empty()
            && let Some(end) = defence
        {
            let mut year = 1;
            while let Some(date) = at(12 * year).filter(|d| *d < end) {
                self.annual_reports.push(Milestone {
                    deadline: Some(date),
                    ..Default::default()
                });
                year += 1;
            }
        }
        let grant = &mut self.brazil.grant;
        if grant.active() && grant.start.is_none() {
            grant.start = Some(start);
        }
        if grant.active() && grant.months == 0 {
            grant.months = self.brazil.level.typical_grant_months();
        }
    }

    /// Year of study (1-based) on `date`, counted from the start.
    pub fn year_of_study(&self, date: NaiveDate) -> Option<u32> {
        let start = self.start?;
        let mut year = 1;
        while start.checked_add_months(Months::new(12 * year)).is_some_and(|d| d <= date) {
            year += 1;
        }
        (date >= start).then_some(year)
    }

    /// The milestone a `PhdStep::key` refers to.
    pub fn milestone_mut(&mut self, key: &str) -> Option<&mut Milestone> {
        match key {
            "initial" => Some(&mut self.initial),
            "confirmation" => Some(&mut self.confirmation),
            "final" => Some(&mut self.final_assessment),
            "examiners" => Some(&mut self.examiners),
            "intention" => Some(&mut self.intention),
            "submission" => Some(&mut self.submission),
            "amendments" => Some(&mut self.amendments),
            "credits" => Some(&mut self.brazil.credits),
            "proficiency" => Some(&mut self.brazil.proficiency),
            "qualification" => Some(&mut self.brazil.qualification),
            "defence" => Some(&mut self.brazil.defence_deadline),
            _ if key.starts_with("custom-") => self
                .custom_steps
                .iter_mut()
                .find(|c| format!("custom-{}", c.id) == key)
                .map(|c| &mut c.milestone),
            _ => {
                let n: usize = key.strip_prefix("annual")?.parse().ok()?;
                self.annual_reports.get_mut(n.checked_sub(1)?)
            }
        }
    }

    /// The earliest deadline not yet met.
    pub fn next_step(&self) -> Option<PhdStep> {
        self.steps()
            .into_iter()
            .filter(|s| !s.milestone.done && s.milestone.deadline.is_some())
            .min_by_key(|s| s.milestone.deadline)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Student {
    pub id: Uuid,
    pub b_number: String,
    pub name: String,
    pub email: String,
    pub course: String,
    pub archived: bool,
    pub notes: String,
    pub fyp: Option<FypRecord>,
    pub placement: Option<PlacementRecord>,
    pub advisee: Option<AdviseeRecord>,
    pub phd: Option<PhdRecord>,
    /// Their work is marked by me, though I don't supervise them.
    pub marking: Option<MarkingRecord>,
    pub timetable: Timetable,
    /// Local students: has reasonable adjustments.
    pub rar: bool,
    /// The adjustments; sensitive, so only shown after the password.
    pub rar_notes: String,
    /// Modules carried from the previous semester.
    pub modules: PendingModules,
    /// Anything to remember about the student, each on a date and shown
    /// under Needs attention a while before it.
    pub reminders: Vec<CustomStep>,
}

impl Default for Student {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            b_number: String::new(),
            name: String::new(),
            email: String::new(),
            course: String::new(),
            archived: false,
            notes: String::new(),
            fyp: None,
            placement: None,
            advisee: None,
            phd: None,
            marking: None,
            timetable: Timetable::default(),
            rar: false,
            rar_notes: String::new(),
            reminders: Vec::new(),
            modules: PendingModules::default(),
        }
    }
}

/// What the student number is called: this university's B number, or the
/// registration number at an external student's own university.
pub fn id_label(external: bool) -> &'static str {
    if external { "Registration #" } else { "B Number" }
}

/// Whether `text` is a valid Brazilian CPF (11 digits with both check digits
/// right), with or without dots and dash.
pub fn is_cpf(text: &str) -> bool {
    let digits: Vec<u32> = text.chars().filter_map(|c| c.to_digit(10)).collect();
    let only_digits_and_marks = text.trim().chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-');
    if digits.len() != 11 || !only_digits_and_marks || digits.iter().all(|d| *d == digits[0]) {
        return false;
    }
    let check = |n: usize| {
        let sum: u32 = digits[..n].iter().enumerate().map(|(i, d)| d * (n as u32 + 1 - i as u32)).sum();
        (sum * 10 % 11) % 10
    };
    check(9) == digits[9] && check(10) == digits[10]
}

/// Whether `text` is shaped like a UK National Insurance number: two
/// letters, six digits and A–D, with or without spaces (e.g. QQ 12 34 56 C).
pub fn is_ni_number(text: &str) -> bool {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() == 9
        && chars[..2].iter().all(char::is_ascii_alphabetic)
        && chars[2..8].iter().all(char::is_ascii_digit)
        && matches!(chars[8].to_ascii_uppercase(), 'A'..='D')
}

/// A number hidden behind dots: shaped like a CPF when it is one, otherwise
/// one dot per character (at least 6, at most 12).
pub fn masked(number: &str) -> String {
    let text = number.trim();
    if text.is_empty() {
        String::new()
    } else if is_cpf(text) {
        "•••.•••.•••-••".into()
    } else {
        "•".repeat(text.chars().count().clamp(6, 12))
    }
}

impl Student {
    /// Registered at another university (an external research student).
    pub fn external(&self) -> bool {
        self.phd.as_ref().is_some_and(|p| p.external)
    }

    /// Studies here: neither external nor on the SUST programme.
    pub fn local(&self, settings: &Settings) -> bool {
        !self.external() && !self.fyp.as_ref().is_some_and(|f| settings.is_sust(&f.programme))
    }

    /// Local advisees, project and placement students have their modules followed up.
    pub fn follows_modules(&self, settings: &Settings) -> bool {
        self.local(settings) && (self.advisee.is_some() || self.fyp.is_some() || self.placement.is_some())
    }

    /// The registration number is shown as dots until revealed.
    pub fn number_hidden(&self, settings: &Settings) -> bool {
        settings.hide_external_ids && self.external() && !self.b_number.trim().is_empty()
    }

    /// The number as shown in lists: dots while it is hidden.
    pub fn shown_number(&self, settings: &Settings) -> String {
        if self.number_hidden(settings) {
            masked(&self.b_number)
        } else {
            self.b_number.clone()
        }
    }

    /// Every meeting across the project, advisee and PhD roles.
    pub fn meetings(&self) -> impl Iterator<Item = &Meeting> {
        let fyp = self.fyp.iter().flat_map(|f| &f.meetings);
        let advisee = self
            .advisee
            .iter()
            .flat_map(|a| a.s1.meetings.iter().chain(&a.s2.meetings));
        let phd = self.phd.iter().flat_map(|p| &p.meetings);
        fyp.chain(advisee).chain(phd)
    }

    /// Every meeting, with how long it repeats by default.
    pub fn meetings_spanned(&self) -> impl Iterator<Item = (Span, &Meeting)> {
        let undergraduate = self.fyp.iter().flat_map(|f| &f.meetings).chain(
            self.advisee.iter().flat_map(|a| a.s1.meetings.iter().chain(&a.s2.meetings)),
        );
        let phd = self.phd.iter().flat_map(|p| &p.meetings);
        undergraduate.map(|m| (Span::Teaching, m)).chain(phd.map(|m| (Span::PastTeaching, m)))
    }

    pub fn meetings_mut(&mut self) -> impl Iterator<Item = &mut Meeting> {
        let fyp = self.fyp.iter_mut().flat_map(|f| &mut f.meetings);
        let advisee = self
            .advisee
            .iter_mut()
            .flat_map(|a| a.s1.meetings.iter_mut().chain(&mut a.s2.meetings));
        let phd = self.phd.iter_mut().flat_map(|p| &mut p.meetings);
        fyp.chain(advisee).chain(phd)
    }

    /// Name and B number, for titles, calendar files and messages. An
    /// external student's registration number may be a national ID, so it
    /// is never part of it.
    pub fn display_name(&self) -> String {
        let number = if self.external() { "" } else { self.b_number.as_str() };
        match (self.name.is_empty(), number.is_empty()) {
            (false, false) => format!("{} ({number})", self.name),
            (false, true) => self.name.clone(),
            (true, false) => number.into(),
            (true, true) => "(unnamed student)".into(),
        }
    }

    /// The name alone, for event titles, invites and the dashboard; the
    /// number only when there is no name.
    pub fn title_name(&self) -> String {
        match self.name.trim() {
            "" => self.display_name(),
            name => name.to_string(),
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        if query.is_empty() {
            return true;
        }
        let q = query.to_lowercase();
        let company = self.placement.as_ref().map(|p| p.company.as_str());
        let thesis = self.phd.as_ref().map(|p| p.title.as_str());
        let marking = self.marking.as_ref();
        [
            Some(self.name.as_str()),
            Some(self.b_number.as_str()),
            Some(self.email.as_str()),
            Some(self.course.as_str()),
            company,
            thesis,
            marking.map(|m| m.title.as_str()),
            marking.map(|m| m.company.as_str()),
            marking.map(|m| m.supervisor_name.as_str()),
        ]
        .into_iter()
        .flatten()
        .any(|field| field.to_lowercase().contains(&q))
    }
}

// ---------------------------------------------------------------------------
// A new academic year
// ---------------------------------------------------------------------------

/// The academic year after `year`: "2026/27" gives "2027/28", "2026/2027"
/// gives "2027/2028" and "2026-27" gives "2027-28".
pub fn next_academic_year(year: &str) -> Option<String> {
    let year = year.trim();
    let split = year.find(|c: char| !c.is_ascii_digit())?;
    let (first, rest) = year.split_at(split);
    let sep = rest.chars().next()?;
    let second = &rest[sep.len_utf8()..];
    if first.len() != 4 || second.is_empty() || !second.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start: u32 = first.parse().ok()?;
    let end: u32 = second.parse().ok()?;
    let width = second.len();
    let modulo = 10u32.checked_pow(width as u32)?;
    Some(format!("{}{sep}{:0width$}", start + 1, (end + 1) % modulo))
}

/// A kind of student whose year ends with the academic year.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum YearGroup {
    Projects,
    Placement,
    Advisees,
    Marking,
    Research,
}

impl YearGroup {
    pub const ALL: [YearGroup; 5] =
        [YearGroup::Projects, YearGroup::Placement, YearGroup::Advisees, YearGroup::Marking, YearGroup::Research];

    pub fn label(self) -> &'static str {
        match self {
            YearGroup::Projects => "Project students",
            YearGroup::Placement => "Placement students",
            YearGroup::Advisees => "Studies advisees",
            YearGroup::Marking => "Students I mark",
            YearGroup::Research => "Research students (PhD and MSc)",
        }
    }

    /// Whether `s` has this role.
    pub fn has(self, s: &Student) -> bool {
        match self {
            YearGroup::Projects => s.fyp.is_some(),
            YearGroup::Placement => s.placement.is_some(),
            YearGroup::Advisees => s.advisee.is_some(),
            YearGroup::Marking => s.marking.is_some(),
            YearGroup::Research => s.phd.is_some(),
        }
    }

    /// Their year ends with the academic year; research students carry on.
    pub fn ends_with_the_year(self) -> bool {
        self != YearGroup::Research
    }
}

/// What to do with the fixed dates in Settings when a new year starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixedDates {
    /// On by 52 weeks, so each keeps its weekday.
    MoveOn,
    Clear,
    Keep,
}

/// How far dates move on into the next year: 52 weeks, keeping the weekday.
pub const YEAR_ON: Duration = Duration::weeks(52);

/// Starting a new academic year: its name and dates, and what becomes of
/// last year's students and dates.
#[derive(Clone, Debug)]
pub struct NewYear {
    pub year: String,
    pub sem1_start: Option<NaiveDate>,
    pub sem2_start: Option<NaiveDate>,
    pub sem1_teaching_end: Option<NaiveDate>,
    pub sem2_teaching_end: Option<NaiveDate>,
    pub breaks: Vec<Break>,
    pub summer_start: Option<NaiveDate>,
    pub summer_end: Option<NaiveDate>,
    /// Students whose roles are all in these groups leave.
    pub leaving: HashSet<YearGroup>,
    /// They are deleted rather than archived.
    pub delete: bool,
    /// Students archived before are deleted too.
    pub delete_archived: bool,
    pub fixed_dates: FixedDates,
}

/// A fixed date in Settings, for review when a new year starts.
#[derive(Clone, Debug, PartialEq)]
pub struct FixedDate {
    pub label: String,
    pub date: NaiveDate,
}

/// What starting a new year did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct YearStarted {
    pub archived: usize,
    pub deleted: usize,
}

impl Database {
    /// The next year, with its dates suggested 52 weeks on from this
    /// year's, and last year's students (but not research students) leaving.
    pub fn new_year_plan(&self) -> NewYear {
        let s = &self.settings;
        let on = |d: Option<NaiveDate>| d.map(|d| d + YEAR_ON);
        NewYear {
            year: next_academic_year(&s.academic_year).unwrap_or_else(|| s.academic_year.clone()),
            sem1_start: on(s.sem1_start),
            sem2_start: on(s.sem2_start),
            sem1_teaching_end: on(s.sem1_teaching_end),
            sem2_teaching_end: on(s.sem2_teaching_end),
            breaks: s
                .breaks
                .iter()
                .map(|b| Break { id: Uuid::new_v4(), start: on(b.start), end: on(b.end), ..b.clone() })
                .collect(),
            summer_start: on(s.summer_start),
            summer_end: on(s.summer_end),
            leaving: YearGroup::ALL.into_iter().filter(|g| g.ends_with_the_year()).collect(),
            delete: false,
            delete_archived: false,
            fixed_dates: FixedDates::MoveOn,
        }
    }

    /// The students (not yet archived) who leave with `groups`: every role
    /// they have is in them. Also how many have one of those roles but stay
    /// for another.
    pub fn leaving_students(&self, groups: &HashSet<YearGroup>) -> (Vec<Uuid>, usize) {
        let mut leaving = Vec::new();
        let mut staying = 0;
        for st in self.students.iter().filter(|st| !st.archived) {
            let roles: Vec<YearGroup> = YearGroup::ALL.into_iter().filter(|g| g.has(st)).collect();
            if roles.is_empty() || !roles.iter().any(|g| groups.contains(g)) {
                continue;
            }
            if roles.iter().all(|g| groups.contains(g)) {
                leaving.push(st.id);
            } else {
                staying += 1;
            }
        }
        (leaving, staying)
    }

    /// Active students with a role in `group`.
    pub fn count_in(&self, group: YearGroup) -> usize {
        self.students.iter().filter(|st| !st.archived && group.has(st)).count()
    }

    /// The dates in Settings that don't follow the semester dates: fixed
    /// coursework deadlines, the dates marks are due, and those of MSc
    /// dissertations and placement reports.
    pub fn fixed_dates(&self) -> Vec<FixedDate> {
        let s = &self.settings;
        let mut out = Vec::new();
        for m in &s.modules {
            for cw in &m.courseworks {
                let name = format!("{} {}", m.code, cw.title);
                if let Some(date) = cw.deadline {
                    out.push(FixedDate { label: format!("{name}: deadline"), date });
                }
                if let Some(date) = cw.mark_by {
                    out.push(FixedDate { label: format!("{name}: marks due"), date });
                }
            }
            for i in 0..2 {
                if let Some(date) = m.visit_by[i] {
                    out.push(FixedDate { label: format!("{} visit {}: to be done by", m.code, i + 1), date });
                }
                if let Some(date) = m.visit_mark_by[i] {
                    out.push(FixedDate { label: format!("{} visit {}: mark due", m.code, i + 1), date });
                }
            }
        }
        if let Some(date) = s.msc_mark_by {
            out.push(FixedDate { label: "MSc dissertations: marks due".into(), date });
        }
        if let Some(date) = s.placement_report_mark_by {
            out.push(FixedDate { label: "Placement reports: marks due".into(), date });
        }
        for (label, date) in crate::teaching::fixed_dates(&self.teaching) {
            out.push(FixedDate { label: format!("My Teaching, {label}"), date });
        }
        out
    }

    /// Start the year `plan` describes.
    pub fn start_year(&mut self, plan: &NewYear) -> YearStarted {
        let mut done = YearStarted::default();
        let (leaving, _) = self.leaving_students(&plan.leaving);
        let leaving: HashSet<Uuid> = leaving.into_iter().collect();
        let before = self.students.len();
        self.students.retain(|st| {
            let goes = leaving.contains(&st.id) && plan.delete;
            let old = st.archived && plan.delete_archived;
            !(goes || old)
        });
        done.deleted = before - self.students.len();
        if !plan.delete {
            for st in self.students.iter_mut().filter(|st| leaving.contains(&st.id)) {
                st.archived = true;
                done.archived += 1;
            }
        }

        let s = &mut self.settings;
        s.academic_year = plan.year.trim().to_string();
        s.sem1_start = plan.sem1_start;
        s.sem2_start = plan.sem2_start;
        s.sem1_teaching_end = plan.sem1_teaching_end;
        s.sem2_teaching_end = plan.sem2_teaching_end;
        s.breaks = plan.breaks.clone();
        s.summer_start = plan.summer_start;
        s.summer_end = plan.summer_end;
        let fixed = plan.fixed_dates;
        let change = |date: &mut Option<NaiveDate>| match fixed {
            FixedDates::MoveOn => *date = date.map(|d| d + YEAR_ON),
            FixedDates::Clear => *date = None,
            FixedDates::Keep => {}
        };
        for m in &mut s.modules {
            for cw in &mut m.courseworks {
                change(&mut cw.deadline);
                change(&mut cw.mark_by);
            }
            for date in m.visit_by.iter_mut().chain(&mut m.visit_mark_by) {
                change(date);
            }
        }
        change(&mut s.msc_mark_by);
        change(&mut s.placement_report_mark_by);
        crate::teaching::start_year(&mut self.teaching, fixed);
        done
    }
}

// ---------------------------------------------------------------------------
// Database and derived views
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Database {
    pub version: u32,
    pub settings: Settings,
    pub students: Vec<Student>,
    /// Imported calendar events that aren't linked to a student.
    pub entries: Vec<CalEntry>,
    /// UIDs of imported calendar events the user chose not to import.
    pub ignored_imports: Vec<String>,
    /// The modules I teach (My Teaching).
    pub teaching: Vec<crate::teaching::TaughtModule>,
}

impl Default for Database {
    fn default() -> Self {
        Self {
            version: DB_VERSION,
            settings: Settings::default(),
            students: Vec::new(),
            entries: Vec::new(),
            ignored_imports: Vec::new(),
            teaching: Vec::new(),
        }
    }
}

/// An event from an imported calendar, kept in the calendar without a
/// student. Its date, time, place and repetition work like a meeting's.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct CalEntry {
    pub title: String,
    pub meeting: Meeting,
}

/// Which list of meetings an imported event joins.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MeetingRole {
    Fyp,
    Phd,
    /// The semester is the one the meeting falls in.
    Advisee,
}

impl MeetingRole {
    pub fn label(self) -> &'static str {
        match self {
            MeetingRole::Fyp => "Project meetings",
            MeetingRole::Phd => "Research meetings",
            MeetingRole::Advisee => "Advisee meetings",
        }
    }

    /// The roles of `s` that have meetings.
    pub fn of(s: &Student) -> Vec<MeetingRole> {
        let mut out = Vec::new();
        if s.fyp.is_some() {
            out.push(MeetingRole::Fyp);
        }
        if s.phd.is_some() {
            out.push(MeetingRole::Phd);
        }
        if s.advisee.is_some() {
            out.push(MeetingRole::Advisee);
        }
        out
    }
}

/// An event read from another calendar, ready to become a meeting.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedEvent {
    pub uid: String,
    pub title: String,
    /// Its date, time, place and repetition; `source` is the UID.
    pub meeting: Meeting,
    /// Email addresses of the guests, to suggest a student.
    pub guests: Vec<String>,
    /// It repeats in a way Supervisor can't follow; only its first date is kept.
    pub repeat_dropped: bool,
}

/// Why an event of an imported calendar may not be wanted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Known {
    /// Exported from Supervisor, so it is here already.
    FromSupervisor,
    Imported,
    Skipped,
}

impl Known {
    pub fn label(self) -> &'static str {
        match self {
            Known::FromSupervisor => "from Supervisor",
            Known::Imported => "imported before",
            Known::Skipped => "skipped before",
        }
    }

    /// Importing it again would show it twice.
    pub fn duplicate(self) -> bool {
        self != Known::Skipped
    }
}

/// What to do with one imported event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImportTarget {
    Ignore,
    /// Keep it in the calendar without a student.
    Calendar,
    Student(Uuid, MeetingRole),
}

/// What the calendar's edit dialog can change in an item.
#[derive(Clone, Debug, PartialEq)]
pub struct EventDetails {
    /// Only imported events have a title of their own.
    pub title: Option<String>,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    /// `None` for items without a place (visits).
    pub place: Option<Place>,
}

/// Where a meeting happens.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Place {
    /// `None` for the viva, which only has a location.
    pub online: Option<bool>,
    pub platform: Platform,
    pub link: String,
    pub location: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventKind {
    FypMeeting,
    Visit,
    AdviseeMeeting,
    /// PhD supervision meetings and the viva.
    PhdMeeting,
    Deadline,
    /// Advance notice of a PhD deadline.
    Reminder,
    /// An imported event that isn't linked to a student.
    Other,
    /// A deadline, exam or marking deadline of a module I teach.
    Teaching,
}

/// A dated item derived from the records, used for the dashboard, the
/// calendar and .ics export. Repeating meetings give one event per week.
#[derive(Clone, Debug)]
pub struct Event {
    pub uid: String,
    pub student_id: Uuid,
    pub date: NaiveDate,
    pub time: Option<NaiveTime>,
    pub kind: EventKind,
    pub title: String,
    pub done: bool,
    /// An online meeting or visit.
    pub online: bool,
    /// Service of an online item (online visits use Teams).
    pub platform: Platform,
    /// The meeting's own link, if it has one.
    pub link: String,
    /// Room or company for in-person items; empty otherwise.
    pub location: String,
    /// For a week of a repeating meeting: the series UID and its planned date.
    pub series: Option<(String, NaiveDate)>,
    pub cancelled: bool,
}

impl Event {
    /// The title without the student's name, for privacy mode. Events
    /// without a student (from an imported calendar) are just "Event".
    pub fn anonymous_title(&self) -> &str {
        if self.kind == EventKind::Teaching {
            // Names no student.
            return &self.title;
        }
        if self.student_id.is_nil() {
            return "Event";
        }
        self.title.rsplit_once(" – ").map_or(&self.title, |(title, _)| title)
    }

    /// A week of a repeating meeting that was moved to another day.
    pub fn moved(&self) -> bool {
        self.series
            .as_ref()
            .is_some_and(|(_, planned)| *planned != self.date)
    }

    /// The id of the meeting this is (a week of), if it is a meeting.
    pub fn meeting_id(&self) -> Option<Uuid> {
        let rest = self.uid.strip_prefix("meeting-")?;
        Uuid::parse_str(rest.get(..36)?).ok()
    }

    /// Can be moved, edited and deleted from the calendar: meetings,
    /// visits, the viva and imported events, but not the deadlines that
    /// come from the university's dates.
    pub fn editable(&self) -> bool {
        !matches!(self.kind, EventKind::Deadline | EventKind::Reminder | EventKind::Teaching)
    }

    /// Which placement visit (0 or 1) this is.
    fn visit_index(&self) -> Option<usize> {
        let rest = self.uid.strip_prefix("visit")?;
        let n: usize = rest.get(..1)?.parse().ok()?;
        (1..=2).contains(&n).then(|| n - 1)
    }

    fn is_viva(&self) -> bool {
        self.uid.starts_with("phd-viva-")
    }
}

/// One student's busy time on one day, for the calendar's Timetables toggle.
/// Not an [`Event`]: it can't be selected, moved or exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusyTime {
    pub student_id: Uuid,
    pub date: NaiveDate,
    pub block: BusyBlock,
}

/// A change the calendar can make to a meeting, or to one week of a
/// repeating meeting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeetingChange {
    Held(bool),
    /// Move it to this day and time.
    Postpone(NaiveDate, Option<NaiveTime>),
    /// Cancel a week of a repeating meeting, or bring it back.
    Cancelled(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attendee {
    pub name: String,
    pub email: String,
}

/// How a repeating meeting recurs, for an .ics series.
#[derive(Clone, Debug)]
pub struct SeriesRule {
    pub every_weeks: u8,
    pub until: NaiveDate,
    /// Cancelled and rescheduled weeks.
    pub exceptions: Vec<Occurrence>,
    /// Weeks the rule would have that are left out, in a vacation.
    pub skipped: Vec<NaiveDate>,
}

/// One entry of an .ics file: a single event or a whole repeating series,
/// with the people to invite.
#[derive(Clone, Debug)]
pub struct CalItem {
    /// For a series, its first week with the usual time.
    pub event: Event,
    pub series: Option<SeriesRule>,
    pub attendees: Vec<Attendee>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Severity {
    Overdue,
    Pending,
}

#[derive(Clone, Debug)]
pub struct Attention {
    pub student_id: Uuid,
    pub severity: Severity,
    pub message: String,
    /// The message without the student's name.
    pub detail: String,
    /// A research deadline whose reminder is up and can be put off: the
    /// `PhdStep::key` and the deadline.
    pub later: Option<(String, NaiveDate)>,
}

/// One event per week of `m` (only the meeting itself if it doesn't repeat).
fn push_meeting(
    out: &mut Vec<Event>,
    settings: &Settings,
    student_id: Uuid,
    m: &Meeting,
    kind: EventKind,
    title: String,
) {
    for occ in m.occurrences(settings, Span::of(kind)) {
        let (uid, series) = match m.repeat {
            Some(_) => (m.occurrence_uid(occ.planned), Some((m.uid(), occ.planned))),
            None => (m.uid(), None),
        };
        out.push(Event {
            uid,
            student_id,
            date: occ.date(),
            time: occ.time.or(m.time),
            kind,
            title: title.clone(),
            done: occ.held,
            online: m.online,
            platform: m.platform,
            link: m.link.trim().into(),
            location: m.place(),
            series,
            cancelled: occ.cancelled,
        });
    }
}

/// Move a meeting, or the week of a repeating one planned for `planned`,
/// to `date` at `time`. A week back on its planned day and usual time is
/// no longer marked as moved.
fn reschedule(m: &mut Meeting, planned: Option<NaiveDate>, date: NaiveDate, time: Option<NaiveTime>) {
    match planned {
        None => {
            m.date = Some(date);
            m.time = time;
        }
        Some(planned) => {
            let usual = m.time;
            let mut week = m.occurrence(planned);
            week.moved_to = (date != planned).then_some(date);
            week.time = time.filter(|t| Some(*t) != usual);
            m.set_occurrence(week);
        }
    }
}

/// The attention message for my mark of `what`, due `by`.
fn marking_message(what: &str, severity: Severity, by: NaiveDate) -> String {
    match severity {
        Severity::Overdue => format!("{what} not marked (due {by})"),
        Severity::Pending => format!("{what} to mark by {by}"),
    }
}

/// Items of `events` in the next `days` days that are still to happen.
pub fn upcoming(events: &[Event], today: NaiveDate, days: u32) -> Vec<&Event> {
    let end = today + Duration::days(i64::from(days));
    events
        .iter()
        .filter(|e| !e.done && !e.cancelled && e.date >= today && e.date <= end)
        .collect()
}

impl Database {
    /// Brings a file from an older version up to date. Version 2 says who
    /// marks each coursework and its weight: MEC526's two are marked by the
    /// supervisor alone, 50% each; the MEC528 poster (10%) by the second
    /// marker alone, and its “Coursework 2” is the dissertation (90%); and
    /// the MEng modules get their three courseworks if they had none.
    /// Weights already set, and SUST modules, are left as they are.
    pub fn upgrade(&mut self) {
        if self.version < 2 {
            let settings = &mut self.settings;
            let sust: Vec<String> =
                settings.programmes.iter().filter(|p| settings.is_sust(&p.id)).map(|p| p.id.clone()).collect();
            for m in &mut settings.modules {
                if m.applies_to.iter().any(|p| sust.contains(p)) {
                    continue;
                }
                let two = m.courseworks.len() == 2;
                match m.code.trim().to_uppercase().as_str() {
                    "MEC526" => {
                        for cw in &mut m.courseworks {
                            cw.markers = Markers::Supervisor;
                            if two {
                                cw.weight.get_or_insert(50);
                            }
                        }
                    }
                    "MEC528" => {
                        for cw in &mut m.courseworks {
                            if cw.is_poster() {
                                cw.markers = Markers::Second;
                                if two {
                                    cw.weight.get_or_insert(10);
                                }
                            } else {
                                if cw.title.trim() == "Coursework 2" {
                                    cw.title = "Dissertation".into();
                                }
                                if two {
                                    cw.weight.get_or_insert(90);
                                }
                            }
                        }
                    }
                    "EEE840" | "EEE802" if m.courseworks.is_empty() => m.courseworks = meng_courseworks(),
                    _ => {}
                }
            }
        }
        self.version = self.version.max(DB_VERSION);
    }

    pub fn student(&self, id: Uuid) -> Option<&Student> {
        self.students.iter().find(|s| s.id == id)
    }

    pub fn student_mut(&mut self, id: Uuid) -> Option<&mut Student> {
        self.students.iter_mut().find(|s| s.id == id)
    }

    /// Apply `change` to the meeting behind `event`, or to that week of a
    /// repeating meeting. Returns false if `event` isn't a meeting.
    pub fn change_meeting(&mut self, event: &Event, change: MeetingChange) -> bool {
        let Some(id) = event.meeting_id() else { return false };
        let Some(m) = self.meeting_mut(event.student_id, id) else {
            return false;
        };
        let planned = event.series.as_ref().map(|(_, planned)| *planned);
        match change {
            MeetingChange::Held(held) => match planned {
                None => m.held = held,
                Some(planned) => {
                    let mut week = m.occurrence(planned);
                    week.held = held;
                    m.set_occurrence(week);
                }
            },
            MeetingChange::Postpone(date, time) => reschedule(m, planned, date, time),
            MeetingChange::Cancelled(cancelled) => {
                let Some(planned) = planned else { return false };
                let mut week = m.occurrence(planned);
                week.cancelled = cancelled;
                m.set_occurrence(week);
            }
        }
        true
    }

    /// The meetings of a student or, for the nil id, of the imported events.
    fn meetings_of(&self, student_id: Uuid) -> Box<dyn Iterator<Item = &Meeting> + '_> {
        if student_id.is_nil() {
            Box::new(self.entries.iter().map(|e| &e.meeting))
        } else {
            match self.student(student_id) {
                Some(s) => Box::new(s.meetings()),
                None => Box::new(std::iter::empty()),
            }
        }
    }

    fn meeting_mut(&mut self, student_id: Uuid, id: Uuid) -> Option<&mut Meeting> {
        if student_id.is_nil() {
            return self.entries.iter_mut().map(|e| &mut e.meeting).find(|m| m.id == id);
        }
        self.student_mut(student_id)?.meetings_mut().find(|m| m.id == id)
    }

    /// What the calendar's edit dialog shows for `e`, if it can be edited.
    pub fn event_details(&self, e: &Event) -> Option<EventDetails> {
        if !e.editable() {
            return None;
        }
        if let Some(id) = e.meeting_id() {
            let m = self.meetings_of(e.student_id).find(|m| m.id == id)?;
            let title = self
                .entries
                .iter()
                .find(|x| e.student_id.is_nil() && x.meeting.id == id)
                .map(|x| x.title.clone());
            return Some(EventDetails {
                title,
                date: e.date,
                time: e.time,
                place: Some(Place {
                    online: Some(m.online),
                    platform: m.platform,
                    link: m.link.clone(),
                    location: m.location.clone(),
                }),
            });
        }
        let s = self.student(e.student_id)?;
        if let Some(i) = e.visit_index() {
            let v = &s.placement.as_ref()?.visits[i];
            return Some(EventDetails {
                title: None,
                date: v.date?,
                time: v.time,
                place: None,
            });
        }
        if e.is_viva() {
            let p = s.phd.as_ref()?;
            return Some(EventDetails {
                title: None,
                date: p.viva?,
                time: p.viva_time,
                place: Some(Place {
                    online: None,
                    location: p.viva_location.clone(),
                    ..Default::default()
                }),
            });
        }
        None
    }

    /// Store what was changed in the edit dialog. For a week of a repeating
    /// meeting the day and time change that week only, and the place every
    /// week. Returns false if `e` can't be edited.
    pub fn edit_event(&mut self, e: &Event, d: &EventDetails) -> bool {
        if !e.editable() {
            return false;
        }
        if let Some(id) = e.meeting_id() {
            if let Some(title) = &d.title
                && let Some(x) = self.entries.iter_mut().find(|x| e.student_id.is_nil() && x.meeting.id == id)
            {
                x.title = title.trim().into();
            }
            let Some(m) = self.meeting_mut(e.student_id, id) else {
                return false;
            };
            if let Some(place) = &d.place {
                m.online = place.online.unwrap_or(m.online);
                m.platform = place.platform;
                m.link = place.link.trim().into();
                m.location = place.location.trim().into();
            }
            let planned = e.series.as_ref().map(|(_, planned)| *planned);
            reschedule(m, planned, d.date, d.time);
            return true;
        }
        let visit = e.visit_index();
        let viva = e.is_viva();
        let Some(s) = self.student_mut(e.student_id) else {
            return false;
        };
        if let Some(i) = visit
            && let Some(p) = &mut s.placement
        {
            p.visits[i].date = Some(d.date);
            p.visits[i].time = d.time;
            return true;
        }
        if viva && let Some(p) = &mut s.phd {
            p.viva = Some(d.date);
            p.viva_time = d.time;
            if let Some(place) = &d.place {
                p.viva_location = place.location.trim().into();
            }
            return true;
        }
        false
    }

    /// Move `e` to another day, keeping its time.
    pub fn move_event(&mut self, e: &Event, date: NaiveDate) -> bool {
        let Some(details) = self.event_details(e) else {
            return false;
        };
        self.edit_event(e, &EventDetails { date, ..details })
    }

    /// Delete `e`: a meeting is removed (a week of a repeating one is
    /// cancelled, unless `whole_series`), a visit or the viva loses its
    /// date. Returns false if `e` can't be deleted.
    pub fn delete_event(&mut self, e: &Event, whole_series: bool) -> bool {
        if !e.editable() {
            return false;
        }
        if let Some(id) = e.meeting_id() {
            if let (Some((_, planned)), false) = (&e.series, whole_series) {
                let Some(m) = self.meeting_mut(e.student_id, id) else {
                    return false;
                };
                let mut week = m.occurrence(*planned);
                week.cancelled = true;
                m.set_occurrence(week);
                return true;
            }
            return self.remove_meeting(e.student_id, id);
        }
        let visit = e.visit_index();
        let viva = e.is_viva();
        let Some(s) = self.student_mut(e.student_id) else {
            return false;
        };
        if let Some(i) = visit
            && let Some(p) = &mut s.placement
        {
            p.visits[i].date = None;
            p.visits[i].time = None;
            return true;
        }
        if viva && let Some(p) = &mut s.phd {
            p.viva = None;
            p.viva_time = None;
            return true;
        }
        false
    }

    fn remove_meeting(&mut self, student_id: Uuid, id: Uuid) -> bool {
        let keep = |m: &Meeting| m.id != id;
        if student_id.is_nil() {
            let before = self.entries.len();
            self.entries.retain(|e| keep(&e.meeting));
            return self.entries.len() != before;
        }
        let Some(s) = self.student_mut(student_id) else {
            return false;
        };
        let before = s.meetings().count();
        if let Some(f) = &mut s.fyp {
            f.meetings.retain(keep);
        }
        if let Some(a) = &mut s.advisee {
            a.s1.meetings.retain(keep);
            a.s2.meetings.retain(keep);
        }
        if let Some(p) = &mut s.phd {
            p.meetings.retain(keep);
        }
        s.meetings().count() != before
    }

    /// Why an imported event may not be wanted: it came from Supervisor,
    /// or was imported or skipped before.
    pub fn known_import(&self, uid: &str) -> Option<Known> {
        if uid.ends_with("@supervisor.local") {
            Some(Known::FromSupervisor)
        } else if self
            .students
            .iter()
            .flat_map(Student::meetings)
            .chain(self.entries.iter().map(|e| &e.meeting))
            .any(|m| m.source == uid)
        {
            Some(Known::Imported)
        } else if self.ignored_imports.iter().any(|u| u == uid) {
            Some(Known::Skipped)
        } else {
            None
        }
    }

    /// The student an imported event is probably with: one of the guests,
    /// or named in the title. The role follows words in the title.
    pub fn suggest_student(&self, ev: &ImportedEvent) -> Option<(Uuid, MeetingRole)> {
        let candidates = || {
            self.students
                .iter()
                .filter(|s| !s.archived && !MeetingRole::of(s).is_empty())
        };
        let title = ev.title.to_lowercase();
        let s = candidates()
            .find(|s| {
                let email = s.email.trim();
                !email.is_empty() && ev.guests.iter().any(|g| g.trim().eq_ignore_ascii_case(email))
            })
            .or_else(|| {
                candidates().find(|s| {
                    let name = s.name.trim().to_lowercase();
                    name.len() >= 4 && title.contains(&name)
                })
            })?;
        let roles = MeetingRole::of(s);
        let hinted = |role, words: &[&str]| roles.contains(&role) && words.iter().any(|w| title.contains(w));
        let role = if hinted(MeetingRole::Advisee, &["advis"]) {
            MeetingRole::Advisee
        } else if hinted(MeetingRole::Phd, &["phd", "msc", "research", "supervision", "thesis"]) {
            MeetingRole::Phd
        } else if hinted(MeetingRole::Fyp, &["project", "fyp"]) {
            MeetingRole::Fyp
        } else {
            roles[0]
        };
        Some((s.id, role))
    }

    /// Add the imported events as chosen; the skipped ones are remembered.
    /// Returns how many were added.
    pub fn import(&mut self, choices: Vec<(ImportedEvent, ImportTarget)>) -> usize {
        let mut added = 0;
        for (ev, target) in choices {
            let uid = ev.uid.clone();
            if target == ImportTarget::Ignore {
                if !self.ignored_imports.contains(&uid) {
                    self.ignored_imports.push(uid);
                }
                continue;
            }
            let mut meeting = ev.meeting;
            meeting.source = uid.clone();
            let semester = meeting.date.map(|d| self.settings.semester_of(d));
            let list = match target {
                ImportTarget::Ignore => None,
                ImportTarget::Calendar => {
                    self.entries.push(CalEntry { title: ev.title, meeting });
                    added += 1;
                    self.ignored_imports.retain(|u| *u != uid);
                    continue;
                }
                ImportTarget::Student(id, role) => self.student_mut(id).and_then(|s| match role {
                    MeetingRole::Fyp => s.fyp.as_mut().map(|f| &mut f.meetings),
                    MeetingRole::Phd => s.phd.as_mut().map(|p| &mut p.meetings),
                    MeetingRole::Advisee => s.advisee.as_mut().map(|a| match semester {
                        Some(Semester::S2) => &mut a.s2.meetings,
                        _ => &mut a.s1.meetings,
                    }),
                }),
            };
            if let Some(list) = list {
                list.push(meeting);
                added += 1;
                self.ignored_imports.retain(|u| *u != uid);
            }
        }
        added
    }

    pub fn b_number_taken(&self, b_number: &str, except: Option<Uuid>) -> bool {
        let b = b_number.trim();
        !b.is_empty()
            && self
                .students
                .iter()
                .any(|s| Some(s.id) != except && s.b_number.trim().eq_ignore_ascii_case(b))
    }

    /// The busy stretch of a student's timetable that a meeting at this day
    /// and time would overlap.
    pub fn clash(&self, student_id: Uuid, date: NaiveDate, time: Option<NaiveTime>) -> Option<BusyBlock> {
        self.student(student_id)?.timetable.clash(&self.settings, date, time?)
    }

    /// Busy times of the active students (or just `only`) on the days of
    /// teaching that `keep` accepts, in order.
    pub fn busy_times(&self, only: Option<Uuid>, keep: impl Fn(NaiveDate) -> bool) -> Vec<BusyTime> {
        let mut days = Vec::new();
        for semester in [Semester::S1, Semester::S2] {
            if let (Some(start), Some(end)) = (self.settings.semester_start(semester), self.settings.teaching_end(semester)) {
                days.extend(start.iter_days().take_while(|d| *d <= end).filter(|d| keep(*d)));
            }
        }
        days.sort_unstable();
        days.dedup();
        let mut out = Vec::new();
        for s in self.students.iter().filter(|s| !s.archived && !s.timetable.is_empty() && only.is_none_or(|id| id == s.id)) {
            for &date in &days {
                for block in s.timetable.blocks_on(&self.settings, date) {
                    out.push(BusyTime { student_id: s.id, date, block });
                }
            }
        }
        out.sort_by_key(|b| (b.date, b.block.start));
        out
    }

    /// Every dated item across all active (non-archived) students, including
    /// cancelled weeks of repeating meetings.
    pub fn events(&self) -> Vec<Event> {
        let mut out = Vec::new();
        for s in self.students.iter().filter(|s| !s.archived) {
            self.student_events(s, &mut out);
        }
        self.entry_events(&mut out);
        out.sort_by_key(|e| (e.date, e.time));
        out
    }

    /// The events of no student: imported ones, and my teaching's.
    fn entry_events(&self, out: &mut Vec<Event>) {
        for x in &self.entries {
            push_meeting(out, &self.settings, Uuid::nil(), &x.meeting, EventKind::Other, x.title.clone());
        }
        crate::teaching::events(&self.teaching, &self.settings, out);
    }

    fn student_events(&self, s: &Student, out: &mut Vec<Event>) {
        let settings = &self.settings;
        let name = s.title_name();
        for r in &s.reminders {
            if let Some(date) = r.milestone.deadline {
                out.push(Event {
                    uid: format!("{}-{}", r.reminder_key(), s.id),
                    student_id: s.id,
                    date,
                    time: None,
                    kind: EventKind::Reminder,
                    title: format!("{} – {name}", r.reminder_title()),
                    done: r.milestone.done,
                    online: false,
                    platform: Platform::Teams,
                    link: String::new(),
                    location: String::new(),
                    series: None,
                    cancelled: false,
                });
            }
        }
        if let Some(fyp) = &s.fyp {
            let short = settings.programme_short(&fyp.programme);
            for m in &fyp.meetings {
                push_meeting(
                    out,
                    settings,
                    s.id,
                    m,
                    EventKind::FypMeeting,
                    format!("{short} project meeting – {name}"),
                );
            }
            for module in settings.modules_for(&fyp.programme) {
                for cw in &module.courseworks {
                    let status = fyp.coursework.get(&cw.id);
                    if let Some(date) = settings.effective_deadline(module, cw, status) {
                        out.push(Event {
                            uid: format!("cw-{}-{}", s.id, cw.id),
                            student_id: s.id,
                            date,
                            time: None,
                            kind: EventKind::Deadline,
                            title: format!("{} {} due – {name}", module.code, cw.title),
                            done: status.is_some_and(|st| st.submitted),
                            online: false,
                            platform: Platform::Teams,
                            link: String::new(),
                            location: String::new(),
                            series: None,
                            cancelled: false,
                        });
                    }
                }
            }
        }
        if let Some(p) = &s.placement {
            let module = p.placement_module(settings);
            for (i, v) in p.visits.iter().enumerate() {
                if let Some(by) = module.and_then(|m| m.visit_by[i]) {
                    out.push(Event {
                        uid: format!("visit-by{}-{}", i + 1, s.id),
                        student_id: s.id,
                        date: by,
                        time: None,
                        kind: EventKind::Deadline,
                        title: format!("Placement visit {} to be done – {name}", i + 1),
                        done: v.completed,
                        online: false,
                        platform: Platform::Teams,
                        link: String::new(),
                        location: String::new(),
                        series: None,
                        cancelled: false,
                    });
                }
                if let Some(date) = v.date {
                    out.push(Event {
                        uid: visit_uid(s.id, i),
                        student_id: s.id,
                        date,
                        time: v.time,
                        kind: EventKind::Visit,
                        title: format!(
                            "Placement visit {} ({}) – {name} @ {}",
                            i + 1,
                            v.mode.label(),
                            p.company
                        ),
                        done: v.completed,
                        online: v.mode == VisitMode::Online,
                        platform: Platform::Teams,
                        link: String::new(),
                        location: match v.mode {
                            VisitMode::Online => String::new(),
                            VisitMode::FaceToFace => p.company.trim().into(),
                        },
                        series: None,
                        cancelled: false,
                    });
                }
            }
        }
        if let Some(p) = &s.phd {
            self.phd_events(s, p, &name, out);
        }
        if let Some(a) = &s.advisee {
            for (sem, contact) in [("S1", &a.s1), ("S2", &a.s2)] {
                for (i, m) in contact.meetings.iter().enumerate() {
                    let label = if i == 0 { "meeting" } else { "follow-on" };
                    push_meeting(
                        out,
                        settings,
                        s.id,
                        m,
                        EventKind::AdviseeMeeting,
                        format!("Advisee {sem} {label} – {name}"),
                    );
                }
            }
        }
    }

    fn phd_events(&self, s: &Student, p: &PhdRecord, name: &str, out: &mut Vec<Event>) {
        let degree = p.degree_short();
        for m in &p.meetings {
            push_meeting(
                out,
                &self.settings,
                s.id,
                m,
                EventKind::PhdMeeting,
                format!("{degree} supervision – {name}"),
            );
        }
        if let Some(date) = p.viva {
            let location = p.viva_location.trim();
            let viva = if p.brazilian_programme() { "defence" } else { "viva" };
            out.push(Event {
                uid: format!("phd-viva-{}", s.id),
                student_id: s.id,
                date,
                time: p.viva_time,
                kind: EventKind::PhdMeeting,
                title: format!("{degree} {viva} – {name}"),
                done: p.examined(),
                online: false,
                platform: Platform::Teams,
                link: String::new(),
                location: location.into(),
                series: None,
                cancelled: false,
            });
        }
        if !p.status.active() {
            return;
        }
        for step in p.steps() {
            let Some(due) = step.milestone.deadline else {
                continue;
            };
            let what = step.label.to_lowercase();
            let event = |uid: String, date, kind, title| Event {
                uid,
                student_id: s.id,
                date,
                time: None,
                kind,
                title,
                done: step.milestone.done,
                online: false,
                platform: Platform::Teams,
                link: String::new(),
                location: String::new(),
                series: None,
                cancelled: false,
            };
            out.push(event(
                format!("phd-{}-{}", step.key, s.id),
                due,
                EventKind::Deadline,
                format!("{degree} {what} due – {name}"),
            ));
            if let Some(remind) = step.milestone.reminder(step.lead) {
                out.push(event(
                    format!("phd-{}-reminder-{}", step.key, s.id),
                    remind,
                    EventKind::Reminder,
                    format!("Reminder: {degree} {what} due {} – {name}", due.format("%d %b %Y")),
                ));
            }
        }
        if let Some(end) = p.grant_end() {
            out.push(Event {
                uid: format!("phd-grant-end-{}", s.id),
                student_id: s.id,
                date: end,
                time: None,
                kind: EventKind::Deadline,
                title: format!("{degree} {} grant ends – {name}", p.brazil.grant.agency_label()),
                done: false,
                online: false,
                platform: Platform::Teams,
                link: String::new(),
                location: String::new(),
                series: None,
                cancelled: false,
            });
        }
    }

    /// The people to invite to one of a student's events.
    fn attendees(s: &Student, event: &Event) -> Vec<Attendee> {
        let mut attendees: Vec<Attendee> = Vec::new();
        let mut add = |name: &str, email: &str| {
            let email = email.trim();
            if !email.is_empty()
                && !attendees
                    .iter()
                    .any(|a| a.email.eq_ignore_ascii_case(email))
            {
                attendees.push(Attendee {
                    name: name.trim().into(),
                    email: email.into(),
                });
            }
        };
        match (event.kind, &s.placement) {
            (EventKind::Deadline | EventKind::Reminder, _) => {}
            (EventKind::Visit, Some(p)) => {
                let email = if s.email.trim().is_empty() {
                    &p.professional_email
                } else {
                    &s.email
                };
                add(&s.name, email);
                let visit = p
                    .visits
                    .iter()
                    .enumerate()
                    .find(|(i, _)| visit_uid(s.id, *i) == event.uid);
                if let Some((_, v)) = visit
                    && v.line_manager_attending != TriState::No
                {
                    add(&p.line_manager_name, &p.line_manager_email);
                }
            }
            _ => add(&s.name, &s.email),
        }
        attendees
    }

    /// Calendar entries for the events `pick` selects (cancelled weeks are
    /// skipped). With `as_series`, any week of a repeating meeting brings in
    /// the whole series, once.
    pub fn cal_items(&self, pick: impl Fn(&Event) -> bool, as_series: bool) -> Vec<CalItem> {
        let mut out = Vec::new();
        let mut series_done = HashSet::new();
        let students = self.students.iter().filter(|s| !s.archived).map(Some);
        for s in students.chain([None]) {
            let mut events = Vec::new();
            match s {
                Some(s) => self.student_events(s, &mut events),
                None => self.entry_events(&mut events),
            }
            for e in events.into_iter().filter(|e| !e.cancelled && pick(e)) {
                let attendees = s.map(|s| Self::attendees(s, &e)).unwrap_or_default();
                match &e.series {
                    Some((uid, _)) if as_series => {
                        if series_done.insert(uid.clone())
                            && let Some(item) = self.series_item(uid, e.clone(), attendees)
                        {
                            out.push(item);
                        }
                    }
                    _ => out.push(CalItem {
                        event: e,
                        series: None,
                        attendees,
                    }),
                }
            }
        }
        out.sort_by_key(|i| (i.event.date, i.event.time));
        out
    }

    /// The whole repeating meeting `uid`, from the event of one of its weeks.
    fn series_item(&self, uid: &str, week: Event, attendees: Vec<Attendee>) -> Option<CalItem> {
        let m = self.meetings_of(week.student_id).find(|m| m.uid() == uid)?;
        let repeat = m.repeat.as_ref()?;
        let occurrences = m.occurrences(&self.settings, Span::of(week.kind));
        let last = occurrences.last()?.planned;
        let first = m.date?;
        let planned: HashSet<NaiveDate> = occurrences.iter().map(|o| o.planned).collect();
        let step = Duration::weeks(i64::from(repeat.every_weeks.max(1)));
        let skipped = std::iter::successors(Some(first), |d| Some(*d + step))
            .take_while(|d| *d <= last)
            .filter(|d| !planned.contains(d))
            .collect();
        Some(CalItem {
            event: Event {
                uid: uid.into(),
                date: m.date?,
                time: m.time,
                done: false,
                series: None,
                cancelled: false,
                ..week
            },
            series: Some(SeriesRule {
                every_weeks: repeat.every_weeks.max(1),
                until: last,
                exceptions: occurrences
                    .into_iter()
                    .filter(|o| o.cancelled || o.rescheduled())
                    .collect(),
                skipped,
            }),
            attendees,
        })
    }

    /// The meeting (whole series if it repeats) or visit `uid` of one
    /// student (or, for the nil id, an imported event), ready for an
    /// invite file.
    pub fn invite(&self, student_id: Uuid, uid: &str) -> Option<CalItem> {
        let s = if student_id.is_nil() { None } else { Some(self.student(student_id)?) };
        let mut events = Vec::new();
        match s {
            Some(s) => self.student_events(s, &mut events),
            None => self.entry_events(&mut events),
        }
        let e = events.into_iter().find(|e| {
            !matches!(e.kind, EventKind::Deadline | EventKind::Reminder)
                && (e.uid == uid || e.series.as_ref().is_some_and(|(series, _)| series == uid))
        })?;
        let attendees = s.map(|s| Self::attendees(s, &e)).unwrap_or_default();
        match e.series.as_ref().map(|(series, _)| series.clone()) {
            Some(series) => self.series_item(&series, e, attendees),
            None => Some(CalItem {
                event: e,
                series: None,
                attendees,
            }),
        }
    }

    /// Things that need chasing, most urgent first.
    pub fn attention(&self, today: NaiveDate) -> Vec<Attention> {
        // Shared with `push`, so the item just added can be given more.
        let out = std::cell::RefCell::new(Vec::new());
        let push = |student: &Student, severity, message: String| {
            out.borrow_mut().push(Attention {
                student_id: student.id,
                severity,
                message: format!("{} – {message}", student.title_name()),
                detail: message,
                later: None,
            })
        };
        for s in self.students.iter().filter(|s| !s.archived) {
            for r in &s.reminders {
                let m = &r.milestone;
                let Some(due) = m.deadline.filter(|_| !m.done) else {
                    continue;
                };
                let title = r.reminder_title();
                if due < today {
                    push(s, Severity::Overdue, format!("{title} overdue (due {due})"));
                } else if r.shows_from().is_some_and(|from| from <= today) {
                    push(s, Severity::Pending, format!("{title} due {due}"));
                    if let Some(item) = out.borrow_mut().last_mut() {
                        item.later = Some((r.reminder_key(), due));
                    }
                }
            }
            if let Some(fyp) = &s.fyp {
                if !fyp.initial_contact {
                    push(s, Severity::Pending, "no initial contact yet".into());
                } else if self.settings.is_sust(&fyp.programme) && fyp.reply != ReplyStatus::Replied {
                    let severity = if fyp.reply == ReplyStatus::NoReply {
                        Severity::Overdue
                    } else {
                        Severity::Pending
                    };
                    push(s, severity, format!("initial contact: {}", fyp.reply.label().to_lowercase()));
                }
                for module in self.settings.modules_for(&fyp.programme) {
                    for cw in &module.courseworks {
                        let status = fyp.coursework.get(&cw.id);
                        let submitted = status.is_some_and(|st| st.submitted);
                        if let Some(due) = self.settings.effective_deadline(module, cw, status)
                            && !submitted
                            && due < today
                        {
                            push(
                                s,
                                Severity::Overdue,
                                format!("{} {} not submitted (due {due})", module.code, cw.title),
                            );
                        }
                        // My mark, once there is work to mark.
                        if submitted
                            && cw.markers.supervisor()
                            && !status.is_some_and(|st| st.has_mark(true))
                            && let Some(by) = self.settings.marking_deadline(module, cw, status)
                            && let Some(severity) = self.settings.marking_alert(by, today)
                        {
                            push(s, severity, marking_message(&format!("{} {}", module.code, cw.title), severity, by));
                        }
                    }
                }
            }
            if let Some(m) = &s.marking {
                // My mark is marker 2's.
                let mut due: Vec<(String, NaiveDate)> = Vec::new();
                if m.kind.report().is_some() {
                    if !m.report.has_mark(false)
                        && let Some(by) = m.report_mark_by(&self.settings)
                    {
                        let what = if m.kind == MarkingKind::Msc { "MSc dissertation" } else { "Placement report" };
                        due.push((what.to_string(), by));
                    }
                } else {
                    for (module, cw) in self.settings.second_marked(&m.programme) {
                        let status = m.coursework.get(&cw.id);
                        if !status.is_some_and(|st| st.has_mark(false))
                            && let Some(by) = self.settings.marking_deadline(module, cw, status)
                        {
                            due.push((format!("{} {}", module.code, cw.title), by));
                        }
                    }
                }
                for (what, by) in due {
                    if let Some(severity) = self.settings.marking_alert(by, today) {
                        push(s, severity, marking_message(&what, severity, by));
                    }
                }
            }
            if let Some(p) = &s.placement {
                if self.settings.placement_modules().next().is_some() {
                    let code = p.placement_module(&self.settings).map_or("the placement module".to_string(), |m| m.code.clone());
                    match p.enrolled {
                        TriState::Unknown => push(s, Severity::Pending, format!("check they are enrolled on {code}")),
                        TriState::No => push(s, Severity::Overdue, format!("not enrolled on {code}")),
                        TriState::Yes => {}
                    }
                }
                let module = p.placement_module(&self.settings);
                for (i, v) in p.visits.iter().enumerate() {
                    if let Some(by) = module.and_then(|m| m.visit_mark_by[i])
                        && v.mark.trim().is_empty()
                        && let Some(severity) = self.settings.marking_alert(by, today)
                    {
                        push(s, severity, marking_message(&format!("Visit {}", i + 1), severity, by));
                    }
                    if v.completed {
                        continue;
                    }
                    if let Some(by) = module.and_then(|m| m.visit_by[i]) {
                        if by < today {
                            push(s, Severity::Overdue, format!("visit {} not done (due by {by})", i + 1));
                        } else if v.date.is_some_and(|d| d > by) {
                            push(s, Severity::Pending, format!("visit {} booked after it is due (by {by})", i + 1));
                        } else if v.date.is_none() && by <= today + Duration::days(VISIT_REMINDER_DAYS) {
                            push(s, Severity::Pending, format!("visit {} to be done by {by}, not booked yet", i + 1));
                        }
                    }
                    if v.request_sent.is_some() && v.response != ReplyStatus::Replied {
                        let severity = if v.response == ReplyStatus::NoReply {
                            Severity::Overdue
                        } else {
                            Severity::Pending
                        };
                        push(s, severity, format!("visit {} request: {}", i + 1, v.response.label().to_lowercase()));
                    }
                    if v.date.is_some() && v.line_manager_attending == TriState::Unknown {
                        push(s, Severity::Pending, format!("visit {}: line manager attendance unknown", i + 1));
                    }
                }
            }
            if let Some(p) = s.phd.as_ref().filter(|p| p.status.active()) {
                for step in p.steps() {
                    let m = step.milestone;
                    let Some(due) = m.deadline.filter(|_| !m.done) else {
                        continue;
                    };
                    if due < today {
                        push(s, Severity::Overdue, format!("{} overdue (due {due})", step.label));
                    } else if m.reminder(step.lead).is_some_and(|r| r <= today) {
                        push(s, Severity::Pending, format!("{} due {due}", step.label));
                        if let Some(item) = out.borrow_mut().last_mut() {
                            item.later = Some((step.key.clone(), due));
                        }
                    }
                }
                if let Some(end) = p.visa_end.filter(|_| !p.external) {
                    if end < today {
                        push(s, Severity::Overdue, format!("visa ended {end}"));
                    } else if end <= today + Duration::days(VISA_WARNING_DAYS) {
                        push(s, Severity::Pending, format!("visa ends {end}"));
                    }
                }
                if let Some(grant) = p.brazilian_grant()
                    && let Some(end) = p.grant_end()
                {
                    let who = grant.agency_label();
                    if end < today && today - end <= Duration::days(GRANT_ENDED_DAYS) {
                        push(s, Severity::Pending, format!("{who} grant ended {end}"));
                    } else if end >= today && end <= today + Duration::days(GRANT_WARNING_DAYS) {
                        push(s, Severity::Pending, format!("{who} grant ends {end}"));
                    }
                }
            }
            if let Some(a) = &s.advisee {
                for (sem, c) in [("S1", &a.s1), ("S2", &a.s2)] {
                    if c.contacted_on.is_some() && c.reply != ReplyStatus::Replied {
                        let severity = if c.reply == ReplyStatus::NoReply {
                            Severity::Overdue
                        } else {
                            Severity::Pending
                        };
                        push(s, severity, format!("advisee {sem}: {}", c.reply.label().to_lowercase()));
                    }
                }
            }
        }
        let mut out = out.into_inner();
        crate::teaching::attention(&self.teaching, &self.settings, today, &mut out);
        out.sort_by_key(|a| a.severity);
        out
    }

    /// The projects I mark as second marker, as a table for the poster
    /// session: poster number, B number, name, supervisor and course, in
    /// poster order (those without a number last, by name).
    pub fn poster_table(&self, today: NaiveDate) -> crate::pdf::Table {
        let mut students: Vec<(&Student, &MarkingRecord)> = self
            .students
            .iter()
            .filter(|s| !s.archived)
            .filter_map(|s| Some((s, s.marking.as_ref().filter(|m| m.kind == MarkingKind::Project)?)))
            .collect();
        students.sort_by_cached_key(|(s, m)| (m.poster_order().unwrap_or(u32::MAX), s.name.to_lowercase()));
        let column = |heading: &str, centred| crate::pdf::Column { heading: heading.into(), centred };
        let mut subtitle = vec!["Second marker".to_string()];
        if !self.settings.my_name.trim().is_empty() {
            subtitle[0] = format!("Second marker: {}", self.settings.my_name.trim());
        }
        subtitle.push(self.settings.academic_year.clone());
        let count = match students.len() {
            1 => "1 poster".to_string(),
            n => format!("{n} posters"),
        };
        subtitle.push(count);
        crate::pdf::Table {
            title: "Posters to mark".into(),
            subtitle: subtitle.join(" · "),
            columns: vec![
                column("Poster", true),
                column("B number", false),
                column("Student", false),
                column("Supervisor", false),
                column("Course", false),
            ],
            rows: students
                .iter()
                .map(|(s, m)| {
                    let course = match s.course.trim() {
                        "" => self.settings.programme(&m.programme).map_or_else(|| m.programme.clone(), |p| p.name.clone()),
                        course => course.to_string(),
                    };
                    vec![
                        m.poster_number.trim().trim_start_matches('#').trim().to_string(),
                        s.b_number.trim().to_string(),
                        s.name.trim().to_string(),
                        m.supervisor_name.trim().to_string(),
                        course,
                    ]
                })
                .collect(),
            footer: format!("Made with Supervisor on {}", today.format("%d %B %Y")),
        }
    }

    /// Put off the reminder of research deadline `key` of a student until `until`.
    /// Or of one of the student's own reminders, by its `CustomStep::reminder_key`.
    pub fn remind_later(&mut self, student_id: Uuid, key: &str, until: NaiveDate) -> bool {
        let Some(s) = self.student_mut(student_id) else { return false };
        let m = match s.reminders.iter_mut().find(|r| r.reminder_key() == key) {
            Some(r) => Some(&mut r.milestone),
            None => s.phd.as_mut().and_then(|p| p.milestone_mut(key)),
        };
        let Some(m) = m else {
            return false;
        };
        m.remind_from = Some(until);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn t(hour: u32, minute: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(hour, minute, 0).unwrap()
    }

    /// Semester 1 from Mon 21 Sep 2026 and semester 2 from Mon 25 Jan 2027.
    fn teaching() -> Settings {
        Settings {
            sem1_start: Some(d(2026, 9, 21)),
            sem2_start: Some(d(2027, 1, 25)),
            ..Default::default()
        }
    }

    /// Mondays 09:15–11:00 and 14:15–15:00 in semester 1 only.
    fn monday_lectures() -> Timetable {
        let mut timetable = Timetable::default();
        for hour in [14, 10, 9] {
            timetable.set_busy(Semester::S1, BusySlot { day: 0, hour }, true);
        }
        timetable
    }

    #[test]
    fn adjoining_hours_make_one_block() {
        let timetable = monday_lectures();
        let labels = |day| timetable.blocks(Semester::S1, day).iter().map(|b| b.label()).collect::<Vec<_>>();
        assert_eq!(labels(0), ["09:15–11:00", "14:15–15:00"]);
        assert!(labels(1).is_empty());
        assert!(timetable.blocks(Semester::S2, 0).is_empty());
        assert_eq!(BusySlot { day: 0, hour: 9 }.label(), "09:15–10:00");

        // Setting twice keeps one copy, and removing splits the block.
        let mut timetable = monday_lectures();
        timetable.set_busy(Semester::S1, BusySlot { day: 0, hour: 9 }, true);
        assert_eq!(timetable.s1.len(), 3);
        timetable.set_busy(Semester::S1, BusySlot { day: 0, hour: 10 }, false);
        assert_eq!(timetable.s1.len(), 2);
        assert!(timetable.s1.is_sorted());
        timetable.set_busy(Semester::S1, BusySlot { day: 0, hour: 10 }, false);
        assert_eq!(timetable.s1.len(), 2);
    }

    #[test]
    fn hours_outside_the_grid_are_ignored() {
        let mut timetable = monday_lectures();
        timetable.s1.push(BusySlot { day: 0, hour: 255 });
        assert_eq!(timetable.blocks(Semester::S1, 0).len(), 2);
    }

    #[test]
    fn a_meeting_clashes_if_its_hour_overlaps() {
        let settings = teaching();
        let timetable = monday_lectures();
        let monday = d(2026, 10, 5);
        let clash = |time| timetable.clash(&settings, monday, time).map(|b| b.label());
        let morning = Some("09:15–11:00".to_string());
        assert_eq!(clash(t(8, 15)), None, "ends just as the lecture starts");
        assert_eq!(clash(t(8, 30)), morning, "runs into the lecture");
        assert_eq!(clash(t(9, 15)), morning);
        assert_eq!(clash(t(10, 5)), morning, "the break inside a two-hour lecture is busy");
        assert_eq!(clash(t(10, 59)), morning);
        assert_eq!(clash(t(11, 0)), None, "starts as the lecture finishes");
        assert_eq!(clash(t(13, 15)), None);
        assert_eq!(clash(t(14, 0)), Some("14:15–15:00".to_string()));
        assert_eq!(clash(t(15, 0)), None);
    }

    #[test]
    fn only_teaching_weeks_of_the_right_semester_count() {
        let settings = teaching();
        let timetable = monday_lectures();
        let at_ten = |date| timetable.clash(&settings, date, t(10, 0)).is_some();
        assert!(at_ten(d(2026, 9, 21)), "first day of teaching");
        assert!(!at_ten(d(2026, 9, 14)), "before teaching");
        assert!(at_ten(d(2026, 12, 7)), "week 12");
        assert!(!at_ten(d(2026, 12, 14)), "after teaching");
        assert!(!at_ten(d(2026, 10, 6)), "a Tuesday");
        assert!(!at_ten(d(2027, 2, 1)), "semester 2 has its own timetable");
        let mut second = Timetable::default();
        second.set_busy(Semester::S2, BusySlot { day: 0, hour: 9 }, true);
        assert!(second.clash(&settings, d(2027, 2, 1), t(10, 0)).is_none(), "over by 10:00");
        assert!(second.clash(&settings, d(2027, 2, 1), t(9, 30)).is_some());
        assert!(second.clash(&settings, d(2026, 10, 5), t(9, 30)).is_none());
        // Without the semester's dates there are no teaching weeks to check.
        assert!(timetable.clash(&Settings::default(), d(2026, 10, 5), t(10, 0)).is_none());
    }

    #[test]
    fn meeting_clashes_are_the_weeks_still_to_change() {
        let settings = teaching();
        let timetable = monday_lectures();
        let today = d(2026, 10, 12);
        let one_off = |date, time| Meeting { date: Some(date), time, ..Default::default() };
        let clashes = |m: &Meeting| timetable.meeting_clashes(m, Span::Teaching, &settings, today);
        assert_eq!(clashes(&one_off(d(2026, 10, 19), Some(t(10, 0)))).len(), 1);
        assert!(clashes(&one_off(d(2026, 10, 19), None)).is_empty(), "no time yet");
        assert!(clashes(&one_off(d(2026, 10, 5), Some(t(10, 0)))).is_empty(), "already past");
        let held = Meeting { held: true, ..one_off(d(2026, 10, 19), Some(t(10, 0))) };
        assert!(clashes(&held).is_empty());

        let first = d(2026, 10, 5);
        let mut series = Meeting {
            repeat: Some(Repeat { until: Some(first + Duration::weeks(3)), ..Default::default() }),
            ..one_off(first, Some(t(10, 0)))
        };
        // 5 Oct has passed; 12, 19 and 26 Oct are to come.
        let planned = |m: &Meeting| clashes(m).iter().map(|c| c.planned).collect::<Vec<_>>();
        assert_eq!(planned(&series), [d(2026, 10, 12), d(2026, 10, 19), d(2026, 10, 26)]);
        series.set_occurrence(Occurrence { planned: d(2026, 10, 12), cancelled: true, ..Default::default() });
        series.set_occurrence(Occurrence { planned: d(2026, 10, 19), time: Some(t(12, 0)), ..Default::default() });
        series.set_occurrence(Occurrence { planned: d(2026, 10, 26), moved_to: Some(d(2026, 10, 27)), ..Default::default() });
        assert!(planned(&series).is_empty(), "cancelled, later that day, and moved to a free day");
        series.set_occurrence(Occurrence { planned: d(2026, 10, 26), moved_to: Some(d(2026, 11, 2)), ..Default::default() });
        let moved = clashes(&series);
        assert_eq!((moved[0].planned, moved[0].date), (d(2026, 10, 26), d(2026, 11, 2)), "moved onto a busy Monday");
    }

    #[test]
    fn busy_times_are_of_active_students_in_teaching() {
        let mut db = Database { settings: teaching(), ..Default::default() };
        let student = |name: &str, archived| Student {
            name: name.into(),
            archived,
            timetable: monday_lectures(),
            ..Default::default()
        };
        db.students = vec![student("Ana", false), student("Ben", false), student("Old", true), Student::default()];
        let october = |date: NaiveDate| date >= d(2026, 10, 5) && date < d(2026, 10, 12);
        let week = db.busy_times(None, october);
        assert_eq!(week.len(), 4, "two blocks of two students");
        assert!(week.iter().all(|b| b.date == d(2026, 10, 5) && b.student_id != db.students[2].id));
        assert!(week.windows(2).all(|w| w[0].block.start <= w[1].block.start));
        let ana = db.students[0].id;
        assert_eq!(db.busy_times(Some(ana), october).len(), 2);
        // Twelve Mondays of semester 1, none of semester 2 or the weeks between.
        assert_eq!(db.busy_times(Some(ana), |_| true).len(), 24);
        assert_eq!(db.clash(ana, d(2026, 10, 5), Some(t(10, 0))).map(|b| b.label()).as_deref(), Some("09:15–11:00"));
        assert_eq!(db.clash(ana, d(2026, 10, 5), None), None);
        assert_eq!(db.clash(Uuid::nil(), d(2026, 10, 5), Some(t(10, 0))), None);
    }

    #[test]
    fn timetables_survive_saving_and_older_files_have_none() {
        let student = Student { timetable: monday_lectures(), ..Default::default() };
        let json = serde_json::to_string(&student).unwrap();
        assert_eq!(serde_json::from_str::<Student>(&json).unwrap(), student);
        let older: Student = serde_json::from_str(r#"{"name":"Grace"}"#).unwrap();
        assert!(older.timetable.is_empty());
    }

    #[test]
    fn deadline_from_week_and_override() {
        let mut settings = Settings {
            sem1_start: Some(d(2026, 9, 21)),
            ..Default::default()
        };
        let module = settings.modules[0].clone();
        let cw = &module.courseworks[0]; // Week 8
        assert_eq!(settings.template_deadline(&module, cw), Some(d(2026, 11, 9)));

        let status = CwStatus {
            deadline_override: Some(d(2026, 11, 20)),
            ..Default::default()
        };
        assert_eq!(
            settings.effective_deadline(&module, cw, Some(&status)),
            Some(d(2026, 11, 20))
        );

        settings.sem1_start = None;
        assert_eq!(settings.template_deadline(&module, cw), None);
    }

    #[test]
    fn sust_courses() {
        let mut s = Settings::default();
        assert!(s.is_sust("Sust"));
        assert!(!s.is_sust("BEng"));
        s.programmes.push(Programme {
            id: "x".into(),
            list: "sust".into(),
            ..Default::default()
        });
        assert!(s.is_sust("x"));
    }

    #[test]
    fn modules_per_programme() {
        let s = Settings::default();
        let codes = |p| s.modules_for(p).map(|m| m.code.clone()).collect::<Vec<_>>();
        assert_eq!(codes("BEng"), ["MEC526", "MEC528"]);
        assert_eq!(codes("Sust"), ["MEC526", "MEC528"]);
        assert_eq!(codes("MEng"), ["EEE840"]);
        assert_eq!(codes("MEngGermany"), ["EEE802"]);
        assert_eq!(s.programme_lists(), ["BEng", "MEng", "SUST"]);
    }

    #[test]
    fn older_files_still_load() {
        // Before courses were editable: `kind` enum names and no `programmes`.
        let json = r#"{"version":1,"settings":{"academic_year":"2026/27","modules":[
            {"code":"EEE802","name":"x","semester":"FullYear","applies_to":["MEngGermany"],"courseworks":[]}]},
            "students":[{"name":"Tom","fyp":{"kind":"MEngGermany","meetings":[{"date":"2026-10-01","held":true}]}}]}"#;
        let db: Database = serde_json::from_str(json).unwrap();
        assert_eq!(
            db.students[0].fyp.as_ref().unwrap().programme,
            "MEngGermany"
        );
        assert_eq!(db.settings.programme("MEngGermany").unwrap().list, "MEng");
        assert_eq!(db.settings.modules_for("MEngGermany").count(), 1);
        assert!(
            db.students[0].fyp.as_ref().unwrap().meetings[0]
                .repeat
                .is_none()
        );
        // Settings added since then take their defaults.
        assert_eq!(db.settings.marking_reminder_days, MARKING_REMINDER_DAYS);
        assert!(!db.settings.manual_save);
    }

    #[test]
    fn the_next_academic_year_follows_the_way_it_is_written() {
        assert_eq!(next_academic_year("2026/27").as_deref(), Some("2027/28"));
        assert_eq!(next_academic_year("2026/2027").as_deref(), Some("2027/2028"));
        assert_eq!(next_academic_year(" 2026-27 ").as_deref(), Some("2027-28"));
        assert_eq!(next_academic_year("2099/00").as_deref(), Some("2100/01"));
        assert_eq!(next_academic_year("2099/2100").as_deref(), Some("2100/2101"));
        assert_eq!(next_academic_year("Year 1"), None);
        assert_eq!(next_academic_year(""), None);
    }

    #[test]
    fn a_new_year_lets_last_years_students_go_and_moves_the_dates_on() {
        let mut db = Database { settings: teaching(), ..Default::default() };
        db.settings.modules[0].courseworks[0].mark_by = Some(d(2026, 12, 1));
        db.settings.msc_mark_by = Some(d(2027, 9, 10));
        let student = |name: &str| Student { name: name.into(), ..Default::default() };
        let advisee = Student { advisee: Some(AdviseeRecord::default()), ..student("Advisee") };
        let phd = Student { phd: Some(ResearchGroup::Phd.new_record()), ..student("PhD") };
        let both = Student { advisee: Some(AdviseeRecord::default()), phd: Some(ResearchGroup::Phd.new_record()), ..student("Both") };
        let old = Student { archived: true, fyp: Some(FypRecord::default()), ..student("Old") };
        let no_role = student("No role");
        db.students.extend([advisee, phd, both, old, no_role]);
        let id = |db: &Database, name: &str| db.students.iter().find(|s| s.name == name).map(|s| s.id);

        let mut plan = db.new_year_plan();
        assert_eq!(plan.year, "2027/28");
        assert_eq!(plan.sem1_start, Some(d(2027, 9, 20)), "52 weeks on: a Monday again");
        assert!(!plan.leaving.contains(&YearGroup::Research));
        let (leaving, staying) = db.leaving_students(&plan.leaving);
        assert_eq!(leaving, vec![id(&db, "Advisee").unwrap()]);
        assert_eq!(staying, 1, "Both stays for their research");
        assert_eq!(db.fixed_dates().len(), 2);

        let mut archived = db.clone();
        let done = archived.start_year(&plan);
        assert_eq!(done, YearStarted { archived: 1, deleted: 0 });
        let s = &archived.settings;
        assert_eq!((s.academic_year.as_str(), s.sem2_start), ("2027/28", Some(d(2028, 1, 24))));
        assert_eq!(s.modules[0].courseworks[0].mark_by, Some(d(2027, 11, 30)));
        assert_eq!(s.msc_mark_by, Some(d(2028, 9, 8)));
        let archived_names: Vec<_> = archived.students.iter().filter(|s| s.archived).map(|s| s.name.as_str()).collect();
        assert_eq!(archived_names, ["Advisee", "Old"]);

        plan.delete = true;
        plan.delete_archived = true;
        plan.fixed_dates = FixedDates::Clear;
        let done = db.start_year(&plan);
        assert_eq!(done, YearStarted { archived: 0, deleted: 2 });
        let names: Vec<_> = db.students.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["PhD", "Both", "No role"]);
        assert!(db.fixed_dates().is_empty());
    }

    #[test]
    fn marks_are_due_20_working_days_after_the_deadline_or_on_a_date_moved_by_an_extension() {
        let settings = teaching();
        let module = settings.modules[0].clone();
        let mut cw = module.courseworks[0].clone(); // Week 8: 9 Nov
        assert_eq!(cw.mark_days, Some(MARKING_WORKING_DAYS), "the regulations by default");
        assert_eq!(settings.marking_deadline(&module, &cw, None), Some(d(2026, 12, 7)));
        let extension = CwStatus {
            deadline_override: Some(d(2026, 11, 16)),
            ..Default::default()
        };
        assert_eq!(settings.marking_deadline(&module, &cw, Some(&extension)), Some(d(2026, 12, 14)));

        cw.mark_days = None;
        assert_eq!(settings.marking_deadline(&module, &cw, None), None, "not set");

        // A date wins, and moves on with the extension.
        cw.mark_days = Some(20);
        cw.mark_by = Some(d(2026, 12, 1));
        assert_eq!(settings.marking_deadline(&module, &cw, None), Some(d(2026, 12, 1)));
        assert_eq!(settings.marking_deadline(&module, &cw, Some(&extension)), Some(d(2026, 12, 8)));
        // With no deadline to measure an extension from, the date stands.
        let no_semester = Settings::default();
        assert_eq!(no_semester.marking_deadline(&module, &cw, Some(&extension)), Some(d(2026, 12, 1)));
    }

    #[test]
    fn working_days_leave_out_weekends_and_vacations_but_not_weeks_without_lectures() {
        let s = year_with_holidays();
        // Monday to Friday, and a weekend between.
        assert_eq!(s.working_days_after(d(2026, 11, 2), 4), d(2026, 11, 6));
        assert_eq!(s.working_days_after(d(2026, 11, 2), 5), d(2026, 11, 9));
        assert_eq!(s.working_days_after(d(2026, 11, 2), 20), d(2026, 11, 30));
        // A deadline on a Saturday counts from the Monday.
        assert_eq!(next_working_day(&s.breaks, d(2026, 11, 7)), d(2026, 11, 9));
        assert_eq!(s.working_days_after(d(2026, 11, 7), 20), d(2026, 12, 7));
        assert_eq!(s.working_days_after(d(2026, 11, 7), 0), d(2026, 11, 9));
        // Christmas vacation (14 Dec – 1 Jan) doesn't count: from Fri 4 Dec
        // there are 5 working days to 11 Dec, and 15 more from 4 Jan.
        assert_eq!(s.working_days_after(d(2026, 12, 4), 20), d(2027, 1, 22));
        // A deadline in the vacation counts from the first day back.
        assert_eq!(s.working_days_after(d(2026, 12, 18), 20), d(2027, 2, 1));
        // Revision week has no lectures, but is worked: 20 working days
        // from Fri 30 Apr is Fri 28 May.
        assert!(s.is_working_day(d(2027, 5, 5)));
        assert_eq!(s.working_days_after(d(2027, 4, 30), 20), d(2027, 5, 28));
        // Counting back and forth.
        assert_eq!(s.working_days_between(d(2026, 11, 2), d(2026, 11, 30)), 20);
        assert_eq!(s.working_days_between(d(2026, 11, 30), d(2026, 11, 2)), -20);
        assert_eq!(s.working_days_between(d(2026, 12, 11), d(2027, 1, 4)), 1);
        assert_eq!(s.working_days_between(d(2026, 11, 6), d(2026, 11, 6)), 0);
    }

    /// The attention items about marking, as (severity, detail).
    fn marking_items(db: &Database, today: NaiveDate) -> Vec<(Severity, String)> {
        db.attention(today)
            .into_iter()
            .filter(|a| a.detail.contains("mark"))
            .map(|a| (a.severity, a.detail))
            .collect()
    }

    #[test]
    fn work_i_have_not_marked_is_flagged_as_marks_fall_due() {
        let mut db = Database { settings: teaching(), ..Default::default() };
        db.settings.modules[0].courseworks[0].mark_days = Some(15); // MEC526 CW1: marks due 30 Nov
        let cw = db.settings.modules[0].courseworks[0].id;
        let submitted = CwStatus {
            submitted: true,
            ..Default::default()
        };
        db.students.push(Student {
            name: "Ann".into(),
            fyp: Some(FypRecord {
                programme: "BEng".into(),
                initial_contact: true,
                coursework: HashMap::from([(cw, submitted)]),
                ..Default::default()
            }),
            ..Default::default()
        });

        assert!(marking_items(&db, d(2026, 11, 26)).is_empty(), "4 days before");
        assert_eq!(
            marking_items(&db, d(2026, 11, 27)),
            vec![(Severity::Pending, "MEC526 Coursework 1 to mark by 2026-11-30".into())]
        );
        assert_eq!(
            marking_items(&db, d(2026, 12, 1)),
            vec![(Severity::Overdue, "MEC526 Coursework 1 not marked (due 2026-11-30)".into())]
        );
        db.settings.marking_reminder_days = 10;
        assert_eq!(marking_items(&db, d(2026, 11, 20)).len(), 1, "reminded earlier");

        // Marked, or nothing handed in to mark: nothing to say about marking.
        let status = db.students[0].fyp.as_mut().unwrap().coursework.get_mut(&cw).unwrap();
        status.mark_1 = "65".into();
        assert!(marking_items(&db, d(2026, 12, 1)).is_empty());
        let status = db.students[0].fyp.as_mut().unwrap().coursework.get_mut(&cw).unwrap();
        status.mark_1.clear();
        status.submitted = false;
        assert!(marking_items(&db, d(2026, 12, 1)).is_empty());
    }

    #[test]
    fn work_i_mark_for_other_supervisors_is_flagged_too() {
        let mut db = Database { settings: teaching(), ..Default::default() };
        db.settings.msc_mark_by = Some(d(2026, 12, 10));
        let msc = Student {
            name: "Mo".into(),
            marking: Some(MarkingRecord { kind: MarkingKind::Msc, ..Default::default() }),
            ..Default::default()
        };
        db.students.push(msc);
        assert_eq!(marking_items(&db, d(2026, 12, 8)), vec![(Severity::Pending, "MSc dissertation to mark by 2026-12-10".into())]);
        // Their own date wins over the one in Settings.
        db.students[0].marking.as_mut().unwrap().mark_by = Some(d(2027, 1, 15));
        assert!(marking_items(&db, d(2026, 12, 11)).is_empty());
        // My mark is marker 2's.
        db.students[0].marking.as_mut().unwrap().report.mark_2 = "70".into();
        assert!(marking_items(&db, d(2027, 1, 16)).is_empty());

        // A project: the courseworks the second marker marks.
        let dissertation = db.settings.modules[1].courseworks[1].id; // MEC528 Dissertation
        db.settings.modules[1].courseworks[1].mark_by = Some(d(2027, 5, 14));
        db.students[0].marking = Some(MarkingRecord {
            kind: MarkingKind::Project,
            programme: "BEng".into(),
            ..Default::default()
        });
        assert_eq!(
            marking_items(&db, d(2027, 5, 12)),
            vec![(Severity::Pending, "MEC528 Dissertation to mark by 2027-05-14".into())]
        );
        let marked = CwStatus { mark_2: "58".into(), ..Default::default() };
        db.students[0].marking.as_mut().unwrap().coursework.insert(dissertation, marked);
        assert!(marking_items(&db, d(2027, 5, 15)).is_empty());
    }

    #[test]
    fn placement_students_are_checked_against_the_placement_module() {
        let mut db = Database::default();
        db.students.push(Student {
            name: "Pat".into(),
            placement: Some(PlacementRecord::default()),
            ..Default::default()
        });
        let enrolment = |db: &Database| -> Vec<(Severity, String)> {
            db.attention(d(2026, 10, 1))
                .into_iter()
                .filter(|a| a.detail.contains("enrolled"))
                .map(|a| (a.severity, a.detail))
                .collect()
        };
        assert!(enrolment(&db).is_empty(), "no placement module to check against");

        let placement = |code: &str| Module {
            code: code.into(),
            name: "Placement".into(),
            applies_to: vec![PLACEMENT_MODULE.into()],
            ..Default::default()
        };
        db.settings.modules.push(placement("EEE501"));
        assert_eq!(enrolment(&db), vec![(Severity::Pending, "check they are enrolled on EEE501".into())]);
        assert_eq!(db.settings.modules_for("BEng").filter(|m| m.code == "EEE501").count(), 0, "not a course's module");
        let p = || PlacementRecord { enrolled: TriState::No, ..Default::default() };
        db.students[0].placement = Some(p());
        assert_eq!(enrolment(&db), vec![(Severity::Overdue, "not enrolled on EEE501".into())]);
        db.students[0].placement.as_mut().unwrap().enrolled = TriState::Yes;
        assert!(enrolment(&db).is_empty());

        // With two, the student's own is the one chosen.
        db.settings.modules.push(placement("EEE502"));
        let second = db.settings.modules.last().unwrap().id;
        db.students[0].placement = Some(p());
        assert_eq!(enrolment(&db), vec![(Severity::Overdue, "not enrolled on the placement module".into())]);
        db.students[0].placement.as_mut().unwrap().module = Some(second);
        assert_eq!(enrolment(&db), vec![(Severity::Overdue, "not enrolled on EEE502".into())]);
    }

    #[test]
    fn teaching_calendar() {
        let mut s = Settings {
            sem1_start: Some(d(2026, 9, 21)),
            sem2_start: Some(d(2027, 1, 25)),
            ..Default::default()
        };
        // Friday of week 12 unless set.
        assert_eq!(s.teaching_end(Semester::S1), Some(d(2026, 12, 11)));
        assert_eq!(s.teaching_week(d(2026, 9, 21)), Some((Semester::S1, 1)));
        assert_eq!(s.teaching_week(d(2026, 10, 26)), Some((Semester::S1, 6)));
        assert_eq!(s.teaching_week(d(2026, 12, 14)), None);
        s.sem1_teaching_end = Some(d(2026, 12, 18));
        assert_eq!(s.teaching_week(d(2026, 12, 14)), Some((Semester::S1, 13)));
        assert_eq!(s.semester_of(d(2027, 2, 1)), Semester::S2);
        assert_eq!(s.teaching_end(Semester::S2), Some(d(2027, 4, 16)));
        // Week 1 starting mid-week still ends on the Friday of week 12.
        assert_eq!(
            Settings::default_teaching_end(d(2026, 9, 23), &[]),
            d(2026, 12, 11)
        );
    }

    /// 2026/27: Christmas, Easter and revision week, and the summer semester.
    fn year_with_holidays() -> Settings {
        Settings {
            sem1_start: Some(d(2026, 9, 21)),
            sem2_start: Some(d(2027, 1, 25)),
            breaks: vec![
                Break::new("Christmas vacation", d(2026, 12, 14), d(2027, 1, 1), BreakKind::Vacation),
                Break::new("Easter vacation", d(2027, 3, 22), d(2027, 4, 2), BreakKind::Vacation),
                // May Day is the Monday before.
                Break::new("Revision week", d(2027, 5, 4), d(2027, 5, 7), BreakKind::NoLectures),
            ],
            summer_start: Some(d(2027, 5, 31)),
            summer_end: Some(d(2027, 9, 10)),
            ..Default::default()
        }
    }

    #[test]
    fn teaching_weeks_stop_for_a_vacation() {
        let s = year_with_holidays();
        // Christmas comes after semester 1's twelve weeks: nothing changes.
        assert_eq!(s.teaching_end(Semester::S1), Some(d(2026, 12, 11)));
        assert_eq!(s.teaching_week(d(2027, 3, 19)), Some((Semester::S2, 8)));
        assert_eq!(s.teaching_week(d(2027, 3, 22)), None);
        assert_eq!(s.teaching_week(d(2027, 4, 2)), None);
        assert_eq!(s.teaching_week(d(2027, 4, 5)), Some((Semester::S2, 9)), "carries on after Easter");
        assert_eq!(s.teaching_week(d(2027, 4, 30)), Some((Semester::S2, 12)));
        assert_eq!(s.teaching_end(Semester::S2), Some(d(2027, 4, 30)), "Friday of week 12, two weeks later");
        assert_eq!(s.teaching_week(d(2027, 5, 4)), None);
        // Coursework due in week 10 is due after Easter.
        let cw = CourseworkTemplate { week: Some(10), ..Default::default() };
        assert_eq!(cw.resolve_deadline(s.sem2_start, &s.breaks), Some(d(2027, 4, 12)));
        assert_eq!(cw.resolve_deadline(s.sem2_start, &[]), Some(d(2027, 3, 29)));
    }

    #[test]
    fn what_each_date_is() {
        let s = year_with_holidays();
        assert_eq!(s.period(d(2027, 2, 1)), Period::Teaching(Semester::S2, 2));
        assert!(matches!(s.period(d(2026, 12, 25)), Period::Break(b) if b.name == "Christmas vacation"));
        // The weekend in the middle of Easter is still Easter.
        assert!(matches!(s.period(d(2027, 3, 27)), Period::Break(b) if b.name == "Easter vacation"));
        assert!(matches!(s.period(d(2027, 5, 5)), Period::Break(b) if b.name == "Revision week"));
        assert!(matches!(s.week_period(d(2027, 5, 3)), Period::Break(b) if b.name == "Revision week"), "May Day doesn't stop it");
        assert_eq!(s.period(d(2027, 5, 17)), Period::Outside);
        assert_eq!(s.period(d(2027, 5, 31)), Period::Summer(1));
        assert_eq!(s.period(d(2027, 9, 10)), Period::Summer(15));
        assert_eq!(s.period(d(2027, 9, 13)), Period::Outside);
        // No lectures in a holiday, so no timetable clashes.
        assert_eq!(s.lectures_on(d(2027, 3, 23)), None);
        assert_eq!(s.lectures_on(d(2027, 4, 6)), Some(Semester::S2));
    }

    #[test]
    fn repeating_meetings_skip_vacations_and_only_research_ones_go_on_in_revision_week() {
        let s = year_with_holidays();
        let m = Meeting {
            date: Some(d(2027, 3, 1)),
            repeat: Some(Repeat::default()),
            ..Default::default()
        };
        let research = Span::PastTeaching;
        let weeks: Vec<NaiveDate> = m.occurrences(&s, research).iter().map(|o| o.planned).collect();
        assert!(!weeks.contains(&d(2027, 3, 22)) && !weeks.contains(&d(2027, 3, 29)), "none at Easter");
        assert!(weeks.contains(&d(2027, 3, 15)) && weeks.contains(&d(2027, 4, 5)));
        // Monday of revision week is May Day, out of it: the Tuesday meeting is in.
        let tuesday = Meeting { date: Some(d(2027, 3, 2)), ..m.clone() };
        assert_eq!(s.default_repeat_end(d(2027, 3, 2), research), Some((d(2027, 5, 7), "end of revision week".into())));
        assert_eq!(tuesday.occurrences(&s, research).last().map(|o| o.planned), Some(d(2027, 5, 4)));
        // Undergraduates are met in the 12 teaching weeks only: not in revision week.
        let undergraduate = Span::Teaching;
        assert_eq!(s.default_repeat_end(d(2027, 3, 2), undergraduate), Some((d(2027, 4, 30), "end of teaching".into())));
        assert_eq!(tuesday.occurrences(&s, undergraduate).last().map(|o| o.planned), Some(d(2027, 4, 27)));
        // Something recorded for an Easter week keeps it.
        let mut kept = m.clone();
        kept.set_occurrence(Occurrence { held: true, ..Occurrence::planned(d(2027, 3, 22)) });
        assert!(kept.occurrences(&s, research).iter().any(|o| o.planned == d(2027, 3, 22)));
        // A meeting starting in the summer runs until it ends, whoever it is with.
        for span in [research, undergraduate] {
            assert_eq!(s.default_repeat_end(d(2027, 6, 7), span), Some((d(2027, 9, 10), "end of the summer semester".into())));
        }
        let summer = Meeting { date: Some(d(2027, 6, 7)), ..m };
        assert_eq!(summer.occurrences(&s, undergraduate).len(), 14);
    }

    #[test]
    fn project_meetings_stop_with_teaching_when_revision_week_follows_it() {
        // Semester 1 teaching ends Fri 11 Dec; 14–23 Dec is a revision week.
        let mut s = teaching();
        s.breaks = vec![Break::new("Revision week", d(2026, 12, 14), d(2026, 12, 23), BreakKind::NoLectures)];
        let mut db = Database { settings: s, ..Default::default() };
        let meeting = Meeting { date: Some(d(2026, 11, 2)), repeat: Some(Repeat::default()), ..Default::default() };
        db.students.push(Student {
            name: "Ann".into(),
            fyp: Some(FypRecord { programme: "BEng".into(), meetings: vec![meeting.clone()], ..Default::default() }),
            phd: Some(PhdRecord { meetings: vec![meeting], ..Default::default() }),
            ..Default::default()
        });
        let last = |kind| db.events().into_iter().filter(|e| e.kind == kind).map(|e| e.date).max();
        assert_eq!(last(EventKind::FypMeeting), Some(d(2026, 12, 7)));
        assert_eq!(last(EventKind::PhdMeeting), Some(d(2026, 12, 21)), "research meetings go on in revision week");
    }

    #[test]
    fn holidays_move_on_with_the_new_year() {
        let db = Database { settings: year_with_holidays(), ..Default::default() };
        let plan = db.new_year_plan();
        assert_eq!(plan.breaks[0].start, Some(d(2027, 12, 13)));
        assert_eq!(plan.summer_start, Some(d(2028, 5, 29)));
        let mut db = db;
        db.start_year(&plan);
        assert_eq!(db.settings.breaks.len(), 3);
        assert_eq!(db.settings.summer_end, Some(d(2028, 9, 8)));
    }

    #[test]
    fn calendar_marks_meetings_held_and_postpones_them() {
        let one_off = Meeting {
            date: Some(d(2026, 10, 5)),
            time: NaiveTime::from_hms_opt(14, 0, 0),
            ..Default::default()
        };
        let weekly = Meeting {
            date: Some(d(2026, 10, 6)),
            repeat: Some(Repeat {
                until: Some(d(2026, 11, 3)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut db = Database::default();
        db.students.push(Student {
            advisee: Some(AdviseeRecord {
                s1: SemesterContact {
                    meetings: vec![one_off.clone(), weekly.clone()],
                    ..Default::default()
                },
                ..Default::default()
            }),
            phd: Some(PhdRecord {
                viva: Some(d(2026, 10, 7)),
                ..Default::default()
            }),
            ..Default::default()
        });
        let find = |db: &Database, uid: &str| db.events().into_iter().find(|e| e.uid == uid).unwrap();

        let e = find(&db, &one_off.uid());
        assert_eq!(e.meeting_id(), Some(one_off.id));
        assert!(db.change_meeting(&e, MeetingChange::Held(true)));
        assert!(find(&db, &one_off.uid()).done);
        let later = NaiveTime::from_hms_opt(15, 30, 0);
        assert!(db.change_meeting(&e, MeetingChange::Postpone(d(2026, 10, 9), later)));
        let moved = find(&db, &one_off.uid());
        assert_eq!((moved.date, moved.time), (d(2026, 10, 9), later));

        // One week of a repeating meeting: only that week changes.
        let week = find(&db, &weekly.occurrence_uid(d(2026, 10, 13)));
        assert!(db.change_meeting(&week, MeetingChange::Held(true)));
        assert!(db.change_meeting(&week, MeetingChange::Postpone(d(2026, 10, 15), None)));
        let week = find(&db, &weekly.occurrence_uid(d(2026, 10, 13)));
        assert!(week.done && week.moved());
        assert_eq!(week.date, d(2026, 10, 15));
        assert!(!find(&db, &weekly.occurrence_uid(d(2026, 10, 20))).done);
        assert!(db.change_meeting(&week, MeetingChange::Held(false)));
        assert!(!find(&db, &weekly.occurrence_uid(d(2026, 10, 13))).done);

        // Not meetings.
        let viva = find(&db, &format!("phd-viva-{}", db.students[0].id));
        assert_eq!(viva.meeting_id(), None);
        assert!(!db.change_meeting(&viva, MeetingChange::Held(true)));
    }

    #[test]
    fn calendar_edits_moves_and_deletes() {
        let at = |h| NaiveTime::from_hms_opt(h, 0, 0);
        let one_off = Meeting {
            date: Some(d(2026, 10, 5)),
            time: at(14),
            location: "MG.201".into(),
            ..Default::default()
        };
        let weekly = Meeting {
            date: Some(d(2026, 10, 6)),
            time: at(10),
            repeat: Some(Repeat {
                until: Some(d(2026, 11, 3)),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut placement = PlacementRecord::default();
        placement.visits[1].date = Some(d(2026, 11, 2));
        placement.visits[1].time = at(11);
        let mut db = Database::default();
        db.students.push(Student {
            fyp: Some(FypRecord {
                meetings: vec![one_off.clone(), weekly.clone()],
                ..Default::default()
            }),
            placement: Some(placement),
            phd: Some(PhdRecord {
                viva: Some(d(2026, 10, 7)),
                ..Default::default()
            }),
            ..Default::default()
        });
        let id = db.students[0].id;
        let find = |db: &Database, uid: &str| db.events().into_iter().find(|e| e.uid == uid);

        // Edit a one-off meeting: day, time and place.
        let e = find(&db, &one_off.uid()).unwrap();
        let mut details = db.event_details(&e).unwrap();
        assert_eq!(details.title, None);
        assert_eq!(details.place.as_ref().unwrap().location, "MG.201");
        details.date = d(2026, 10, 8);
        details.time = at(9);
        details.place = Some(Place {
            online: Some(true),
            platform: Platform::GoogleMeet,
            link: " meet.google.com/abc-defg-hij ".into(),
            location: "MG.201".into(),
        });
        assert!(db.edit_event(&e, &details));
        let e = find(&db, &one_off.uid()).unwrap();
        assert_eq!((e.date, e.time, e.online, e.platform), (d(2026, 10, 8), at(9), true, Platform::GoogleMeet));
        assert_eq!(e.link, "meet.google.com/abc-defg-hij");

        // Drag a week of a repeating meeting: only that week moves, keeping its time.
        let week = find(&db, &weekly.occurrence_uid(d(2026, 10, 13))).unwrap();
        assert!(db.move_event(&week, d(2026, 10, 14)));
        let week = find(&db, &weekly.occurrence_uid(d(2026, 10, 13))).unwrap();
        assert!(week.moved());
        assert_eq!((week.date, week.time), (d(2026, 10, 14), at(10)));
        // Back on its day it's no longer a change.
        assert!(db.move_event(&week, d(2026, 10, 13)));
        let m = &db.students[0].fyp.as_ref().unwrap().meetings[1];
        assert!(m.repeat.as_ref().unwrap().exceptions.is_empty());

        // Delete one week (cancelled, then restored), then the whole series.
        let week = find(&db, &weekly.occurrence_uid(d(2026, 10, 20))).unwrap();
        assert!(db.delete_event(&week, false));
        assert!(find(&db, &weekly.occurrence_uid(d(2026, 10, 20))).unwrap().cancelled);
        assert!(db.change_meeting(&week, MeetingChange::Cancelled(false)));
        assert!(!find(&db, &weekly.occurrence_uid(d(2026, 10, 20))).unwrap().cancelled);
        assert!(db.delete_event(&week, true));
        assert!(find(&db, &weekly.occurrence_uid(d(2026, 10, 27))).is_none());
        assert_eq!(db.students[0].meetings().count(), 1);

        // A visit and the viva move and lose their date; deadlines can't be touched.
        let visit = find(&db, &visit_uid(id, 1)).unwrap();
        assert!(db.move_event(&visit, d(2026, 11, 4)));
        assert_eq!(find(&db, &visit_uid(id, 1)).unwrap().time, at(11));
        let viva = find(&db, &format!("phd-viva-{id}")).unwrap();
        let mut details = db.event_details(&viva).unwrap();
        details.place.as_mut().unwrap().location = "Room 5".into();
        assert!(db.edit_event(&viva, &details));
        assert_eq!(db.students[0].phd.as_ref().unwrap().viva_location, "Room 5");
        assert!(db.delete_event(&visit, false) && db.delete_event(&viva, false));
        assert!(find(&db, &visit_uid(id, 1)).is_none() && find(&db, &format!("phd-viva-{id}")).is_none());
        let deadline = Event {
            uid: "cw-x".into(),
            kind: EventKind::Deadline,
            ..viva
        };
        assert!(!deadline.editable() && db.event_details(&deadline).is_none());
        assert!(!db.delete_event(&deadline, true));
    }

    #[test]
    fn importing_events() {
        let mut db = Database::default();
        db.settings.sem2_start = Some(d(2027, 1, 25));
        db.students.push(Student {
            name: "Ana Silva".into(),
            email: "ana.silva@ulster.ac.uk".into(),
            phd: Some(PhdRecord::default()),
            advisee: Some(AdviseeRecord::default()),
            ..Default::default()
        });
        db.students.push(Student {
            name: "Bob Jones".into(),
            fyp: Some(FypRecord::default()),
            ..Default::default()
        });
        let (ana, bob) = (db.students[0].id, db.students[1].id);
        let event = |uid: &str, title: &str, date, guests: &[&str]| ImportedEvent {
            uid: uid.into(),
            title: title.into(),
            meeting: Meeting {
                date: Some(date),
                ..Default::default()
            },
            guests: guests.iter().map(|g| g.to_string()).collect(),
            repeat_dropped: false,
        };
        // The student is found by a guest's address or by name in the title.
        let chat = event("a", "Catch-up", d(2026, 11, 3), &["Ana.Silva@ulster.ac.uk"]);
        assert_eq!(db.suggest_student(&chat), Some((ana, MeetingRole::Phd)));
        let advising = event("b", "Advisee meeting – Ana Silva", d(2027, 2, 1), &[]);
        assert_eq!(db.suggest_student(&advising), Some((ana, MeetingRole::Advisee)));
        let project = event("c", "bob jones project", d(2026, 11, 4), &[]);
        assert_eq!(db.suggest_student(&project), Some((bob, MeetingRole::Fyp)));
        let dentist = event("d", "Dentist", d(2026, 11, 5), &[]);
        assert_eq!(db.suggest_student(&dentist), None);
        let skipped = event("e", "Seminar", d(2026, 11, 6), &[]);

        let added = db.import(vec![
            (chat, ImportTarget::Student(ana, MeetingRole::Phd)),
            (advising, ImportTarget::Student(ana, MeetingRole::Advisee)),
            (dentist, ImportTarget::Calendar),
            (skipped, ImportTarget::Ignore),
        ]);
        assert_eq!(added, 3);
        let s = &db.students[0];
        assert_eq!(s.phd.as_ref().unwrap().meetings[0].source, "a");
        assert_eq!(s.advisee.as_ref().unwrap().s2.meetings.len(), 1, "February is semester 2");
        assert_eq!(db.entries[0].title, "Dentist");
        let other = db.events().into_iter().find(|e| e.kind == EventKind::Other).unwrap();
        assert_eq!((other.title.as_str(), other.student_id), ("Dentist", Uuid::nil()));
        assert_eq!(db.cal_items(|e| e.kind == EventKind::Other, true).len(), 1);

        // Seen again: imported, skipped, or exported by Supervisor itself.
        assert_eq!(db.known_import("a"), Some(Known::Imported));
        assert_eq!(db.known_import("d"), Some(Known::Imported));
        assert_eq!(db.known_import("e"), Some(Known::Skipped));
        assert_eq!(db.known_import("meeting-x@supervisor.local"), Some(Known::FromSupervisor));
        assert!(Known::Imported.duplicate() && Known::FromSupervisor.duplicate() && !Known::Skipped.duplicate());
        assert_eq!(db.known_import("new"), None);

        // An imported event can be renamed, and deleted.
        let mut details = db.event_details(&other).unwrap();
        details.title = Some("Dentist (moved)".into());
        assert!(db.edit_event(&other, &details));
        assert_eq!(db.entries[0].title, "Dentist (moved)");
        assert!(db.delete_event(&other, false));
        assert!(db.entries.is_empty());
    }

    #[test]
    fn grant_starts_with_the_project_and_its_end_can_be_typed_in() {
        let mut p = PhdRecord {
            external: true,
            brazilian: true,
            start: Some(d(2026, 3, 1)),
            ..Default::default()
        };
        p.brazil.grant.agency = "CAPES".into();
        p.brazil.grant.months = 24;
        assert_eq!(p.grant_end(), Some(d(2028, 2, 29)), "from the project start");
        p.brazil.grant.start = Some(d(2026, 4, 1));
        assert_eq!(p.grant_end(), Some(d(2028, 3, 31)), "its own start wins");
        p.brazil.grant.end_override = Some(d(2028, 6, 30));
        assert_eq!(p.grant_end(), Some(d(2028, 6, 30)));
        assert_eq!(p.brazil.grant.calculated_end(p.start), Some(d(2028, 3, 31)));
        p.brazil.grant.agency.clear();
        assert_eq!(p.grant_end(), None, "no grant, no end");
    }

    #[test]
    fn weeks_start_on_monday_or_sunday() {
        let mut settings = Settings::default();
        // Wednesday 28 October 2026, and a Sunday.
        assert_eq!(settings.week_start(d(2026, 10, 28)), d(2026, 10, 26));
        assert_eq!(settings.week_start(d(2026, 11, 1)), d(2026, 10, 26));
        settings.week_starts_sunday = true;
        assert_eq!(settings.week_start(d(2026, 10, 28)), d(2026, 10, 25));
        assert_eq!(settings.week_start(d(2026, 11, 1)), d(2026, 11, 1));
    }

    /// Weekly on Mondays from 2 Nov 2026: the first week held with notes,
    /// the second with notes, the third moved to the Tuesday, the fourth cancelled.
    fn weekly_from_2_nov_with_records() -> (Settings, Meeting) {
        let settings = teaching();
        let mut m = Meeting {
            date: Some(d(2026, 11, 2)),
            time: Some(t(14, 0)),
            repeat: Some(Repeat::default()),
            ..Default::default()
        };
        m.set_occurrence(Occurrence { planned: d(2026, 11, 2), held: true, notes: "First".into(), ..Default::default() });
        m.set_occurrence(Occurrence { planned: d(2026, 11, 9), notes: "Second".into(), ..Default::default() });
        m.set_occurrence(Occurrence { planned: d(2026, 11, 16), moved_to: Some(d(2026, 11, 17)), ..Default::default() });
        m.set_occurrence(Occurrence { planned: d(2026, 11, 23), cancelled: true, ..Default::default() });
        (settings, m)
    }

    fn records(m: &Meeting) -> Vec<(NaiveDate, Option<NaiveDate>)> {
        m.repeat.as_ref().unwrap().exceptions.iter().map(|o| (o.planned, o.moved_to)).collect()
    }

    #[test]
    fn a_new_weekday_moves_the_weeks_records_with_the_meeting() {
        let (settings, m) = weekly_from_2_nov_with_records();
        // Monday to Tuesday: every week's record moves a day, and the week
        // moved to Tuesday is now on its planned day.
        let tuesday = m.with_start(d(2026, 11, 3));
        assert!(m.records_lost(&tuesday, &settings, Span::PastTeaching).is_empty());
        assert_eq!(
            records(&tuesday),
            [(d(2026, 11, 3), None), (d(2026, 11, 10), None), (d(2026, 11, 17), None), (d(2026, 11, 24), None)]
        );
        let mut changed = m.clone();
        changed.replan(tuesday, &settings, Span::PastTeaching);
        let weeks = changed.occurrences(&settings, Span::PastTeaching);
        assert!(weeks[0].held && weeks[0].notes == "First");
        assert_eq!(weeks[1].notes, "Second");
        assert!(weeks[3].cancelled);
        // The week moved to the Tuesday is plain now, and forgotten.
        assert_eq!(changed.repeat.as_ref().unwrap().exceptions.len(), 3);

        // Back to Sunday: the fewest days, so the weeks stay the same weeks.
        let sunday = m.with_start(d(2026, 11, 1));
        assert_eq!(records(&sunday)[0].0, d(2026, 11, 1));
    }

    #[test]
    fn whole_weeks_keep_the_records_on_their_dates_and_say_what_is_lost() {
        let (settings, m) = weekly_from_2_nov_with_records();
        // Starting two weeks later: the first two weeks are no longer weeks of it.
        let later = m.with_start(d(2026, 11, 16));
        let lost: Vec<NaiveDate> = m.records_lost(&later, &settings, Span::PastTeaching).iter().map(|o| o.planned).collect();
        assert_eq!(lost, [d(2026, 11, 2), d(2026, 11, 9)]);
        let mut changed = m.clone();
        changed.replan(later, &settings, Span::PastTeaching);
        assert_eq!(records(&changed), [(d(2026, 11, 16), Some(d(2026, 11, 17))), (d(2026, 11, 23), None)]);

        // Fortnightly: the weeks in between go.
        let mut fortnightly = m.clone();
        fortnightly.repeat.as_mut().unwrap().every_weeks = 2;
        let lost: Vec<NaiveDate> = m.records_lost(&fortnightly, &settings, Span::PastTeaching).iter().map(|o| o.planned).collect();
        assert_eq!(lost, [d(2026, 11, 9), d(2026, 11, 23)]);

        // A record that was already hidden isn't counted, nor deleted.
        let mut ended = m.clone();
        ended.repeat.as_mut().unwrap().until = Some(d(2026, 11, 10));
        let mut both = m.clone();
        both.replan(ended.clone(), &settings, Span::PastTeaching);
        assert_eq!(both.repeat.as_ref().unwrap().exceptions.len(), 2);
        let mut fortnightly_ended = ended.clone();
        fortnightly_ended.repeat.as_mut().unwrap().every_weeks = 2;
        assert_eq!(ended.records_lost(&fortnightly_ended, &settings, Span::PastTeaching).len(), 1, "only 9 Nov, still shown");
    }

    #[test]
    fn stopping_a_repeat_keeps_the_first_week() {
        let (_, m) = weekly_from_2_nov_with_records();
        assert_eq!(m.records_lost_without_repeat().len(), 3);
        let single = m.without_repeat();
        assert!(single.repeat.is_none());
        assert!(single.held);
        assert_eq!(single.notes, "First");
        assert_eq!(single.date, Some(d(2026, 11, 2)));
        assert!(Meeting::default().is_blank());
        assert!(!single.is_blank());
    }

    #[test]
    fn repeating_meeting_weeks() {
        let settings = Settings {
            sem1_start: Some(d(2026, 9, 21)),
            ..Default::default()
        };
        let mut m = Meeting {
            date: Some(d(2026, 11, 2)),
            time: NaiveTime::from_hms_opt(14, 0, 0),
            repeat: Some(Repeat::default()),
            ..Default::default()
        };
        // Weekly from 2 Nov up to the end of teaching (Fri 11 Dec): 6 Mondays.
        let weeks = m.occurrences(&settings, Span::PastTeaching);
        assert_eq!(weeks.len(), 6);
        assert_eq!(weeks.last().unwrap().planned, d(2026, 12, 7));

        m.repeat.as_mut().unwrap().every_weeks = 2;
        assert_eq!(m.occurrences(&settings, Span::PastTeaching).len(), 3);
        m.repeat.as_mut().unwrap().every_weeks = 1;

        m.set_occurrence(Occurrence {
            planned: d(2026, 11, 9),
            cancelled: true,
            ..Default::default()
        });
        m.set_occurrence(Occurrence {
            planned: d(2026, 11, 16),
            moved_to: Some(d(2026, 11, 17)),
            ..Default::default()
        });
        m.set_occurrence(Occurrence {
            planned: d(2026, 11, 23),
            held: true,
            ..Default::default()
        });
        assert_eq!(m.repeat.as_ref().unwrap().exceptions.len(), 3);
        // Back to plain: forgotten.
        m.set_occurrence(Occurrence {
            planned: d(2026, 11, 23),
            ..Default::default()
        });
        assert_eq!(m.repeat.as_ref().unwrap().exceptions.len(), 2);

        let mut db = Database {
            settings,
            ..Default::default()
        };
        let student = Student {
            name: "Ada".into(),
            email: "ada@ulster.ac.uk".into(),
            fyp: Some(FypRecord {
                meetings: vec![m.clone()],
                ..Default::default()
            }),
            ..Default::default()
        };
        let id = student.id;
        db.students.push(student);

        let events: Vec<_> = db
            .events()
            .into_iter()
            .filter(|e| e.kind == EventKind::FypMeeting)
            .collect();
        assert_eq!(events.len(), 6);
        assert_eq!(events.iter().filter(|e| e.cancelled).count(), 1);
        assert!(
            events
                .iter()
                .any(|e| e.moved() && e.date == d(2026, 11, 17))
        );
        let all = db.events();
        let meetings = upcoming(&all, d(2026, 11, 1), 30)
            .iter()
            .filter(|e| e.kind == EventKind::FypMeeting)
            .count();
        assert_eq!(meetings, 4, "cancelled week not upcoming");

        // Invite for the meeting: the whole series with its exceptions.
        let item = db.invite(id, &m.uid()).unwrap();
        let rule = item.series.unwrap();
        assert_eq!(item.event.uid, m.uid());
        assert_eq!(item.event.date, d(2026, 11, 2));
        assert_eq!(rule.until, d(2026, 12, 7));
        assert_eq!(rule.exceptions.len(), 2);

        // Picking two weeks: one series as a series, two events otherwise.
        let picked = [
            m.occurrence_uid(d(2026, 11, 2)),
            m.occurrence_uid(d(2026, 11, 30)),
        ];
        assert_eq!(db.cal_items(|e| picked.contains(&e.uid), true).len(), 1);
        let singles = db.cal_items(|e| picked.contains(&e.uid), false);
        assert_eq!(singles.len(), 2);
        assert!(singles.iter().all(|i| i.series.is_none()));
    }

    #[test]
    fn serde_round_trip() {
        let mut db = Database::default();
        let mut s = Student {
            name: "Ada".into(),
            fyp: Some(FypRecord::default()),
            placement: Some(PlacementRecord::default()),
            advisee: Some(AdviseeRecord::default()),
            ..Default::default()
        };
        s.fyp.as_mut().unwrap().meetings.push(Meeting {
            date: Some(d(2026, 10, 1)),
            ..Default::default()
        });
        db.students.push(s);
        let json = serde_json::to_string(&db).unwrap();
        let back: Database = serde_json::from_str(&json).unwrap();
        assert_eq!(db, back);
    }

    #[test]
    fn invite_attendees() {
        let mut db = Database::default();
        let meeting = Meeting {
            date: Some(d(2026, 10, 30)),
            online: true,
            location: "MG.201".into(),
            ..Default::default()
        };
        let mut placement = PlacementRecord {
            company: "Bombardier".into(),
            line_manager_name: "J. Smith".into(),
            line_manager_email: "j.smith@company.com".into(),
            ..Default::default()
        };
        placement.visits[1].date = Some(d(2026, 11, 5));
        placement.visits[1].line_manager_attending = TriState::Yes;
        let student = Student {
            name: "Ada".into(),
            email: "ada@ulster.ac.uk".into(),
            fyp: Some(FypRecord {
                meetings: vec![meeting.clone()],
                ..Default::default()
            }),
            placement: Some(placement),
            ..Default::default()
        };
        let id = student.id;
        db.students.push(student);

        let inv = db.invite(id, &meeting.uid()).unwrap();
        assert!(inv.event.online);
        assert_eq!(inv.event.location, "", "Teams meetings ignore the room");
        assert_eq!(inv.attendees.len(), 1);
        assert_eq!(inv.attendees[0].email, "ada@ulster.ac.uk");

        // Face-to-face visit: line manager invited, company as the location.
        let inv = db.invite(id, &visit_uid(id, 1)).unwrap();
        assert!(!inv.event.online);
        assert_eq!(inv.event.location, "Bombardier");
        assert_eq!(inv.attendees.len(), 2);
        db.students[0].placement.as_mut().unwrap().visits[1].line_manager_attending = TriState::No;
        assert_eq!(db.invite(id, &visit_uid(id, 1)).unwrap().attendees.len(), 1);

        assert!(db.invite(id, "meeting-unknown").is_none());

        db.students[0].fyp.as_mut().unwrap().meetings[0].online = false;
        assert_eq!(
            db.invite(id, &meeting.uid()).unwrap().event.location,
            "MG.201"
        );
    }

    #[test]
    fn attention_flags_no_reply_and_missing_contact() {
        let mut db = Database::default();
        db.students.push(Student {
            name: "Bob".into(),
            fyp: Some(FypRecord::default()),
            advisee: Some(AdviseeRecord {
                s1: SemesterContact {
                    contacted_on: Some(d(2026, 9, 25)),
                    reply: ReplyStatus::NoReply,
                    ..Default::default()
                },
                ..Default::default()
            }),
            ..Default::default()
        });
        let items = db.attention(d(2026, 10, 21));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].severity, Severity::Overdue);
        assert_eq!(items[1].message, "Bob – no initial contact yet");
        assert_eq!(items[1].detail, "no initial contact yet");
    }

    #[test]
    fn agreed_mark_is_the_average_of_close_marks() {
        let mut cw = CwStatus::default();
        let set = |cw: &mut CwStatus, m1: &str, m2: &str| {
            cw.mark_1 = m1.into();
            cw.mark_2 = m2.into();
            cw.suggest_agreed();
            (cw.agreed_mark.clone(), cw.agreed_unconfirmed)
        };
        assert_eq!(set(&mut cw, "68", ""), (String::new(), false), "one mark only");
        assert_eq!(set(&mut cw, "68", "63%"), ("65.5".into(), true));
        // Within 10% of marker 1's mark: 63 to 77 for a 70.
        assert_eq!(set(&mut cw, "70", "63"), ("66.5".into(), true), "10% is still close");
        assert_eq!(set(&mut cw, "70", "77"), ("73.5".into(), true));
        assert_eq!(cw.marks_apart(), None);
        assert_eq!(set(&mut cw, "70", "56"), (String::new(), false), "20% away: the suggestion goes");
        assert_eq!(cw.marks_apart(), Some(20.0));
        assert_eq!(set(&mut cw, "50", "56"), (String::new(), false), "12% above a 50");
        assert_eq!(set(&mut cw, "60", "56"), ("58".into(), true), "but under 7% below a 60");
        // A confirmed or typed-in mark stays.
        set(&mut cw, "70", "66");
        cw.agreed_unconfirmed = false;
        assert_eq!(set(&mut cw, "70", "50"), ("68".into(), false));
        cw.agreed_mark = "61".into();
        assert_eq!(set(&mut cw, "62", "64"), ("61".into(), false));
        assert_eq!(fmt_mark(67.25), "67.3");
        assert_eq!(parse_mark("A"), None);
    }

    #[test]
    fn anonymous_titles_leave_out_the_student() {
        let event = |student_id, title: &str| Event {
            uid: String::new(),
            student_id,
            date: d(2026, 10, 1),
            time: None,
            kind: EventKind::Visit,
            title: title.into(),
            done: false,
            online: false,
            platform: Platform::Teams,
            link: String::new(),
            location: String::new(),
            series: None,
            cancelled: false,
        };
        let id = Uuid::new_v4();
        assert_eq!(event(id, "BEng project meeting – Bob").anonymous_title(), "BEng project meeting");
        assert_eq!(event(id, "Placement visit 1 (Online) – Bob @ Acme").anonymous_title(), "Placement visit 1 (Online)");
        assert_eq!(event(id, "MEC526 Coursework 1 due – Bob").anonymous_title(), "MEC526 Coursework 1 due");
        assert_eq!(event(Uuid::nil(), "Lunch with Ana").anonymous_title(), "Event");
    }

    #[test]
    fn sust_students_reply_to_the_first_contact() {
        let mut db = Database::default();
        let mut fyp = FypRecord {
            programme: "Sust".into(),
            initial_contact: true,
            initial_contact_on: Some(d(2026, 9, 25)),
            ..Default::default()
        };
        let messages = |db: &Database| db.attention(d(2026, 10, 21)).into_iter().map(|a| a.detail).collect::<Vec<_>>();
        db.students.push(Student {
            name: "Li".into(),
            fyp: Some(fyp.clone()),
            ..Default::default()
        });
        assert_eq!(messages(&db), ["initial contact: awaiting reply"]);
        fyp.reply = ReplyStatus::NoReply;
        db.students[0].fyp = Some(fyp.clone());
        assert_eq!(db.attention(d(2026, 10, 21))[0].severity, Severity::Overdue);
        fyp.reply = ReplyStatus::Replied;
        db.students[0].fyp = Some(fyp.clone());
        assert!(messages(&db).is_empty());
        // Others only need the contact made.
        fyp.programme = "BEng".into();
        fyp.reply = ReplyStatus::Awaiting;
        db.students[0].fyp = Some(fyp);
        assert!(messages(&db).is_empty());
    }

    /// The example from the university system: start 14 Sep 2026.
    fn example_phd() -> PhdRecord {
        let due = |date| Milestone {
            deadline: Some(date),
            ..Default::default()
        };
        PhdRecord {
            start: Some(d(2026, 9, 14)),
            end: Some(d(2029, 9, 14)),
            initial: due(d(2027, 3, 3)),
            confirmation: due(d(2027, 12, 3)),
            final_assessment: due(d(2029, 3, 3)),
            annual_reports: vec![due(d(2027, 5, 1))],
            examiners: due(d(2029, 6, 3)),
            intention: due(d(2029, 6, 3)),
            submission: due(d(2029, 9, 3)),
            ..Default::default()
        }
    }

    #[test]
    fn phd_reminders_match_the_university_system() {
        let p = example_phd();
        let reminders: Vec<(String, Option<NaiveDate>)> = p
            .steps()
            .iter()
            .map(|s| (s.label.clone(), s.milestone.reminder(s.lead)))
            .collect();
        assert_eq!(
            reminders,
            [
                ("Initial assessment", Some(d(2026, 12, 3))),
                ("Confirmation assessment", Some(d(2027, 8, 3))),
                ("Final assessment", Some(d(2028, 8, 3))),
                ("Annual report 2027", Some(d(2027, 4, 1))),
                ("Appoint examiners", Some(d(2029, 5, 3))),
                ("Intention to submit", Some(d(2029, 5, 3))),
                ("Thesis submission", Some(d(2029, 8, 3))),
                ("Amendments", None),
            ]
            .map(|(label, date)| (label.to_string(), date))
        );
        assert_eq!(p.year_of_study(d(2026, 9, 13)), None);
        assert_eq!(p.year_of_study(d(2026, 9, 14)), Some(1));
        assert_eq!(p.year_of_study(d(2027, 9, 14)), Some(2));
        assert_eq!(p.next_step().map(|s| s.label), Some("Initial assessment".into()));
    }

    #[test]
    fn phd_milestones_are_editable_by_key() {
        let mut p = example_phd();
        for step in p.steps() {
            assert!(p.milestone_mut(&step.key).is_some(), "{}", step.key);
        }
        p.milestone_mut("annual1").unwrap().done = true;
        assert!(p.annual_reports[0].done);
        assert!(p.milestone_mut("annual2").is_none());
        assert!(p.milestone_mut("annual0").is_none());
    }

    #[test]
    fn phd_deadlines_reminders_and_attention() {
        let mut p = example_phd();
        p.visa_end = Some(d(2027, 1, 10));
        let db = Database {
            students: vec![Student {
                name: "Priya".into(),
                phd: Some(p),
                ..Default::default()
            }],
            ..Default::default()
        };
        let events = db.events();
        let deadlines = events.iter().filter(|e| e.kind == EventKind::Deadline).count();
        let reminders: Vec<&Event> = events.iter().filter(|e| e.kind == EventKind::Reminder).collect();
        assert_eq!(deadlines, 7);
        assert_eq!(reminders.len(), 7);
        assert_eq!(reminders[0].date, d(2026, 12, 3));
        assert_eq!(reminders[0].title, "Reminder: PhD initial assessment due 03 Mar 2027 – Priya");

        // Reminder date passed: pending. Visa within 90 days: pending.
        let items = db.attention(d(2026, 12, 10));
        let messages: Vec<&str> = items.iter().map(|a| a.message.as_str()).collect();
        assert_eq!(
            messages,
            ["Priya – Initial assessment due 2027-03-03", "Priya – visa ends 2027-01-10"]
        );
        // Deadline passed: overdue, listed first.
        let items = db.attention(d(2027, 3, 4));
        assert_eq!(items[0].severity, Severity::Overdue);
        assert!(items[0].message.contains("Initial assessment overdue"));

        // Met deadlines, and students who have finished, raise nothing.
        let mut db = db;
        let p = db.students[0].phd.as_mut().unwrap();
        p.initial.done = true;
        p.visa_end = None;
        assert!(db.attention(d(2026, 12, 10)).is_empty());
        db.students[0].phd.as_mut().unwrap().status = ResearchStatus::Awarded;
        assert!(db.attention(d(2027, 3, 4)).is_empty());
        assert!(db.events().iter().all(|e| e.kind != EventKind::Deadline));
    }

    #[test]
    fn files_without_phd_records_still_load() {
        let json = r#"{"version":1,"students":[{"name":"Old","fyp":{"programme":"BEng"}}]}"#;
        let db: Database = serde_json::from_str(json).unwrap();
        assert!(db.students[0].phd.is_none());
        let p: PhdRecord = serde_json::from_str("{}").unwrap();
        assert_eq!(p, PhdRecord::default());
    }

    #[test]
    fn older_teams_meetings_load_as_online() {
        let m: Meeting = serde_json::from_str(r#"{"teams":true}"#).unwrap();
        assert!(m.online);
        assert_eq!(m.platform, Platform::Teams);
    }

    #[test]
    fn external_students_start_blank_with_their_own_deadlines() {
        let mut p = ResearchGroup::MscExternal.new_record();
        assert_eq!((p.degree, p.external, p.group()), (ResearchDegree::MSc, true, ResearchGroup::MscExternal));
        let keys = |p: &PhdRecord| p.steps().into_iter().map(|s| s.key).collect::<Vec<_>>();
        assert_eq!(keys(&p), ["amendments"], "no standard assessments");
        assert_eq!(ResearchGroup::Phd.new_record().group(), ResearchGroup::Phd);
        assert!(keys(&ResearchGroup::Phd.new_record()).contains(&"initial".to_string()));

        let exam = CustomStep {
            title: "Qualifying exam".into(),
            milestone: Milestone {
                deadline: Some(d(2027, 4, 30)),
                ..Default::default()
            },
            remind: Lead { amount: 10, unit: LeadUnit::Days },
            ..Default::default()
        };
        let key = format!("custom-{}", exam.id);
        p.custom_steps.push(exam);
        let mut db = Database {
            students: vec![Student {
                name: "Ana".into(),
                phd: Some(p),
                ..Default::default()
            }],
            ..Default::default()
        };
        let events = db.events();
        let titles: Vec<_> = events.iter().map(|e| (e.date, e.title.as_str())).collect();
        assert_eq!(
            titles,
            [
                (d(2027, 4, 20), "Reminder: MSc qualifying exam due 30 Apr 2027 – Ana"),
                (d(2027, 4, 30), "MSc qualifying exam due – Ana"),
            ]
        );
        assert!(db.attention(d(2027, 4, 19)).is_empty());
        assert_eq!(db.attention(d(2027, 4, 20)).len(), 1);

        // Completed through the step key, like the standard steps.
        db.students[0].phd.as_mut().unwrap().milestone_mut(&key).unwrap().done = true;
        assert!(db.attention(d(2027, 5, 1)).is_empty());

        // No reminder when the lead is 0.
        assert_eq!(Lead { amount: 0, unit: LeadUnit::Weeks }.before(d(2027, 4, 30)), None);
        assert_eq!(Lead::months(1).before(d(2027, 3, 31)), Some(d(2027, 2, 28)));
    }

    /// An external doctorate in Brazil started on 1 Mar 2026, with a CAPES
    /// grant and the default rules.
    fn example_brazilian() -> PhdRecord {
        let mut p = ResearchGroup::PhdExternal.new_record();
        p.set_brazilian(true);
        p.start = Some(d(2026, 3, 1));
        p.brazil.grant.agency = "CAPES".into();
        p.suggest_br(&BrRule::default_for(BrLevel::AcademicDoctorate));
        p
    }

    #[test]
    fn brazilian_programmes_suggest_their_own_stages() {
        let p = example_brazilian();
        assert!(p.brazilian_programme() && !p.skip_standard, "ticking brings in the stages");
        assert_eq!((p.brazil.level, p.group()), (BrLevel::AcademicDoctorate, ResearchGroup::PhdExternal));
        let deadlines: Vec<(String, Option<NaiveDate>)> =
            p.steps().iter().map(|s| (s.label.clone(), s.milestone.deadline)).collect();
        assert_eq!(
            deadlines,
            [
                ("Course credits", Some(d(2028, 3, 1))),
                ("Language proficiency", Some(d(2028, 3, 1))),
                ("Qualifying exam", Some(d(2028, 3, 1))),
                ("Annual report 2027", Some(d(2027, 3, 1))),
                ("Annual report 2028", Some(d(2028, 3, 1))),
                ("Annual report 2029", Some(d(2029, 3, 1))),
                ("Thesis to the committee", Some(d(2030, 2, 1))),
                ("Thesis defence", Some(d(2030, 3, 1))),
                ("Final version", None),
            ]
            .map(|(label, date)| (label.to_string(), date))
        );
        for step in p.steps() {
            assert!(p.clone().milestone_mut(&step.key).is_some(), "{}", step.key);
        }
        // CAPES: 48 months for a doctorate, ending the day before.
        assert_eq!(p.brazil.grant.months, 48);
        assert_eq!(p.brazil.grant.start, Some(d(2026, 3, 1)));
        assert_eq!(p.brazil.grant.end_from(None), Some(d(2030, 2, 28)));

        // A parental-leave extension adds to the grant and to the course.
        let mut q = p.clone();
        q.brazil.grant.extension_months = 6;
        q.brazil.extension_months = 6;
        assert_eq!(q.brazil.grant.end_from(None), Some(d(2030, 8, 31)));
        let rule = BrRule::default_for(q.brazil.level);
        assert_eq!(q.br_rule_deadline(&rule), Some(d(2030, 9, 1)));

        // Dates already set are kept.
        q.brazil.qualification.deadline = Some(d(2027, 12, 15));
        q.suggest_br(&rule);
        assert_eq!(q.brazil.qualification.deadline, Some(d(2027, 12, 15)));
        assert_eq!(q.annual_reports.len(), 3);
    }

    #[test]
    fn brazilian_level_picks_the_list_and_titles() {
        let mut p = ResearchGroup::MscExternal.new_record();
        p.set_brazilian(true);
        assert_eq!(p.brazil.level, BrLevel::AcademicMasters);
        p.set_br_level(BrLevel::ProfessionalMasters);
        assert_eq!((p.degree, p.group()), (ResearchDegree::MSc, ResearchGroup::MscExternal));
        assert_eq!((p.degree_label(), p.degree_short()), ("Professional master's", "Prof MSc"));
        let labels: Vec<String> = p.steps().into_iter().map(|s| s.label).collect();
        assert!(labels.contains(&"Final project defence".to_string()), "{labels:?}");
        p.set_br_level(BrLevel::AcademicDoctorate);
        assert_eq!(p.group(), ResearchGroup::PhdExternal);

        // The box only counts for external students; unticking goes back to
        // an external student without standard assessments.
        p.external = false;
        assert!(!p.brazilian_programme());
        assert_eq!(p.degree_label(), "PhD");
        assert!(p.steps().iter().any(|s| s.key == "initial"));
        p.external = true;
        p.set_brazilian(false);
        assert!(p.skip_standard);
        assert_eq!(p.steps().into_iter().map(|s| s.key).collect::<Vec<_>>(), ["amendments"]);
    }

    #[test]
    fn brazilian_events_grants_and_attention() {
        let mut p = example_brazilian();
        p.viva = Some(d(2030, 2, 20));
        let mut db = Database {
            students: vec![Student {
                name: "Ana".into(),
                phd: Some(p),
                ..Default::default()
            }],
            ..Default::default()
        };
        let id = db.students[0].id;
        let events = db.events();
        let title = |uid: String| events.iter().find(|e| e.uid == uid).map(|e| e.title.clone());
        assert_eq!(title(format!("phd-viva-{id}")).as_deref(), Some("PhD defence – Ana"));
        assert_eq!(title(format!("phd-defence-{id}")).as_deref(), Some("PhD thesis defence due – Ana"));
        assert_eq!(title(format!("phd-grant-end-{id}")).as_deref(), Some("PhD CAPES grant ends – Ana"));
        assert_eq!(
            title(format!("phd-qualification-reminder-{id}")).as_deref(),
            Some("Reminder: PhD qualifying exam due 01 Mar 2028 – Ana")
        );

        // Grant ending within 90 days, or ended in the last 30.
        let grant = |db: &Database, today| {
            db.attention(today)
                .into_iter()
                .filter(|a| a.message.contains("grant"))
                .map(|a| a.message)
                .collect::<Vec<_>>()
        };
        assert!(grant(&db, d(2029, 11, 29)).is_empty());
        assert_eq!(grant(&db, d(2029, 12, 1)), ["Ana – CAPES grant ends 2030-02-28"]);
        assert_eq!(grant(&db, d(2030, 3, 30)), ["Ana – CAPES grant ended 2030-02-28"]);
        assert!(grant(&db, d(2030, 4, 1)).is_empty());

        // The defence has a result once its own outcome is set.
        let viva = |db: &Database| db.events().into_iter().find(|e| e.uid == format!("phd-viva-{id}")).unwrap();
        assert!(!viva(&db).done);
        db.students[0].phd.as_mut().unwrap().brazil.outcome = DefenceOutcome::Approved;
        assert!(viva(&db).done);

        // Not on a Brazilian programme any more: no grant, a viva again.
        db.students[0].phd.as_mut().unwrap().brazilian = false;
        let events = db.events();
        assert!(events.iter().all(|e| !e.uid.starts_with("phd-grant-end")));
        assert!(events.iter().any(|e| e.title == "PhD viva – Ana"));
        assert!(grant(&db, d(2029, 12, 1)).is_empty());
    }

    #[test]
    fn brazilian_records_round_trip_and_older_files_load() {
        let mut db = Database::default();
        db.students.push(Student {
            phd: Some(example_brazilian()),
            ..Default::default()
        });
        let json = serde_json::to_string(&db).unwrap();
        assert_eq!(serde_json::from_str::<Database>(&json).unwrap(), db);

        // Files from before: no Brazilian fields, no rules in Settings.
        let json = r#"{"version":1,"settings":{"academic_year":"2026/27"},
            "students":[{"name":"Old","phd":{"external":true,"skip_standard":true}}]}"#;
        let db: Database = serde_json::from_str(json).unwrap();
        let p = db.students[0].phd.as_ref().unwrap();
        assert!(!p.brazilian && !p.brazilian_programme());
        assert_eq!(p.brazil, BrazilRecord::default());
        assert_eq!(db.settings.br_rules, default_br_rules());
        let settings = Settings {
            br_rules: Vec::new(),
            ..Default::default()
        };
        assert_eq!(settings.br_rule(BrLevel::ProfessionalDoctorate).qualification_months, 30);
    }

    #[test]
    fn national_ids_are_recognised_and_masked() {
        assert!(is_cpf("529.982.247-25") && is_cpf("52998224725"));
        assert!(!is_cpf("529.982.247-26"), "wrong check digit");
        assert!(!is_cpf("111.111.111-11") && !is_cpf("B00123456"));
        assert!(is_ni_number("QQ 12 34 56 C") && is_ni_number("qq123456a"));
        assert!(!is_ni_number("QQ123456E") && !is_ni_number("B00123456"));
        assert_eq!(masked("529.982.247-25"), "•••.•••.•••-••");
        assert_eq!(masked("2024"), "••••••");
        assert_eq!(masked("  "), "");
    }

    #[test]
    fn external_registration_numbers_stay_private() {
        let mut settings = Settings::default();
        assert!(settings.hide_external_ids && !settings.reveal_needs_password);
        let mut s = Student {
            name: "Ana".into(),
            b_number: "529.982.247-25".into(),
            phd: Some(ResearchGroup::PhdExternal.new_record()),
            ..Default::default()
        };
        assert!(s.number_hidden(&settings));
        assert_eq!(s.shown_number(&settings), "•••.•••.•••-••");
        // Never in titles, so never in calendar or invite files.
        assert_eq!(s.display_name(), "Ana");
        s.phd.as_mut().unwrap().meetings.push(Meeting {
            date: Some(d(2026, 10, 30)),
            ..Default::default()
        });
        let db = Database {
            students: vec![s.clone()],
            ..Default::default()
        };
        assert!(db.events().iter().all(|e| !e.title.contains("529")));

        settings.hide_external_ids = false;
        assert!(!s.number_hidden(&settings));
        assert_eq!(s.shown_number(&settings), "529.982.247-25");
        // This university's students keep their B number, shown and in titles.
        s.phd.as_mut().unwrap().external = false;
        s.b_number = "B00123456".into();
        settings.hide_external_ids = true;
        assert!(!s.number_hidden(&settings));
        assert_eq!(s.display_name(), "Ana (B00123456)");

        // Older files hide them too.
        let db: Database = serde_json::from_str(r#"{"settings":{"academic_year":"2026/27"}}"#).unwrap();
        assert!(db.settings.hide_external_ids && !db.settings.reveal_needs_password);
    }

    #[test]
    fn external_students_have_no_visa_warnings() {
        let mut p = example_phd();
        p.visa_end = Some(d(2026, 12, 1));
        p.external = true;
        p.skip_standard = true;
        let db = Database {
            students: vec![Student {
                phd: Some(p),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(db.attention(d(2026, 11, 20)).is_empty());
    }

    #[test]
    fn contact_comes_before_the_reply_and_neither_is_in_the_future() {
        let today = d(2026, 11, 2);
        assert_eq!(contact_date_problem(today, None, today), None, "today is fine");
        assert!(contact_date_problem(d(2026, 11, 3), None, today).is_some());
        assert_eq!(contact_date_problem(d(2026, 10, 1), Some(d(2026, 10, 1)), today), None, "same day");
        assert!(contact_date_problem(d(2026, 10, 2), Some(d(2026, 10, 1)), today).is_some());

        assert_eq!(reply_date_problem(today, Some(d(2026, 10, 1)), today), None);
        assert!(reply_date_problem(d(2026, 11, 3), None, today).is_some());
        assert!(reply_date_problem(d(2026, 9, 30), Some(d(2026, 10, 1)), today).is_some());
        assert_eq!(reply_date_problem(d(2026, 9, 30), None, today), None, "they wrote first");
    }

    #[test]
    fn pending_modules_decide_who_the_student_talks_to() {
        let mut settings = Settings::default();
        assert_eq!(settings.escalation(0), None);
        assert_eq!(settings.escalation(1), Some(Escalation::Advisor));
        assert_eq!(settings.escalation(2), Some(Escalation::CourseDirector));
        assert_eq!(settings.escalation(3), Some(Escalation::HeadOfSchool));
        assert_eq!(settings.escalation(9), Some(Escalation::HeadOfSchool));
        settings.course_director_from = 3;
        settings.head_of_school_from = 5;
        assert_eq!(settings.escalation(2), Some(Escalation::Advisor));
        assert_eq!(settings.escalation(4), Some(Escalation::CourseDirector));
    }

    #[test]
    fn only_modules_marked_pending_count() {
        let mut semester = SemesterModules {
            check: ModulesCheck::Pending,
            failed: vec![FailedModule::default(), FailedModule::default()],
        };
        assert_eq!(semester.pending(), 2);
        semester.check = ModulesCheck::AllPassed;
        assert_eq!(semester.pending(), 0);
    }

    #[test]
    fn local_students_exclude_external_and_sust() {
        let settings = Settings::default();
        let fyp = |programme: &str| Some(FypRecord { programme: programme.into(), ..Default::default() });
        let project = Student { fyp: fyp("BEng"), ..Default::default() };
        assert!(project.local(&settings) && project.follows_modules(&settings));
        let advisee = Student { advisee: Some(AdviseeRecord::default()), ..Default::default() };
        assert!(advisee.local(&settings) && advisee.follows_modules(&settings));
        let sust = Student { fyp: fyp("Sust"), advisee: Some(AdviseeRecord::default()), ..Default::default() };
        assert!(!sust.local(&settings) && !sust.follows_modules(&settings));
        let external = Student { phd: Some(ResearchGroup::PhdExternal.new_record()), ..Default::default() };
        assert!(!external.local(&settings));
        let research = Student { phd: Some(ResearchGroup::Phd.new_record()), ..Default::default() };
        assert!(research.local(&settings) && !research.follows_modules(&settings));
    }

    #[test]
    fn older_files_open_without_the_new_fields() {
        let student: Student = serde_json::from_str(r#"{"name":"Old","advisee":{"s1":{},"s2":{}}}"#).unwrap();
        assert!(!student.rar && student.rar_notes.is_empty());
        assert_eq!(student.modules, PendingModules::default());
        assert_eq!(student.advisee.unwrap().year, None);
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!((settings.course_director_from, settings.head_of_school_from), (2, 3));
    }

    #[test]
    fn a_module_with_anything_entered_is_not_blank() {
        assert!(FailedModule::default().is_blank());
        assert!(!FailedModule { code: "ENG502".into(), ..Default::default() }.is_blank());
        assert!(!FailedModule { discussed: true, ..Default::default() }.is_blank());
    }

    #[test]
    fn older_files_learn_who_marks_each_coursework() {
        let cw = |title: &str| CourseworkTemplate::new(title, None);
        let mut db = Database { version: 1, ..Default::default() };
        let module = |code: &str, applies: &str, cws: Vec<CourseworkTemplate>| Module {
            code: code.into(),
            applies_to: vec![applies.into()],
            courseworks: cws,
            ..Default::default()
        };
        let mut weighted = cw("Coursework 2");
        weighted.weight = Some(70);
        db.settings.modules = vec![
            module("MEC526", "BEng", vec![cw("Coursework 1"), weighted]),
            module("MEC528", "BEng", vec![cw("Poster"), cw("Coursework 2")]),
            module("MEC528", "Sust", vec![cw("Poster"), cw("Coursework 2")]),
            module("EEE840", "MEng", Vec::new()),
            module("EEE802", "MEngGermany", vec![cw("Thesis")]),
        ];
        db.upgrade();
        assert_eq!(db.version, DB_VERSION);
        let summary = |m: &Module| -> Vec<(String, Markers, Option<u8>)> {
            m.courseworks.iter().map(|c| (c.title.clone(), c.markers, c.weight)).collect()
        };
        let [mec526, mec528, sust, eee840, eee802] = &db.settings.modules[..] else { panic!() };
        let row = |t: &str, m, w| (t.to_string(), m, w);
        assert_eq!(
            summary(mec526),
            [row("Coursework 1", Markers::Supervisor, Some(50)), row("Coursework 2", Markers::Supervisor, Some(70))],
            "a weight already set is kept"
        );
        assert_eq!(
            summary(mec528),
            [row("Poster", Markers::Second, Some(10)), row("Dissertation", Markers::Both, Some(90))]
        );
        assert_eq!(summary(sust), [row("Poster", Markers::Both, None), row("Coursework 2", Markers::Both, None)]);
        assert_eq!(
            summary(eee840),
            [
                row("Interim report", Markers::Supervisor, Some(10)),
                row("Poster", Markers::Second, Some(10)),
                row("Dissertation", Markers::Both, Some(80)),
            ]
        );
        assert_eq!(summary(eee802), [row("Thesis", Markers::Both, None)], "courseworks already there are kept");

        // New files start with the same.
        assert_eq!(summary(&Database::default().settings.modules[1]), summary(mec528));
        // Once upgraded, a module emptied by hand stays empty.
        db.settings.modules[3].courseworks.clear();
        db.upgrade();
        assert!(db.settings.modules[3].courseworks.is_empty());
    }

    #[test]
    fn final_and_module_marks() {
        let modules = default_modules();
        let meng = modules.iter().find(|m| m.code == "EEE840").unwrap();
        let [interim, poster, dissertation] = &meng.courseworks[..] else { panic!() };
        let status = |m1: &str, m2: &str, agreed: &str| CwStatus {
            mark_1: m1.into(),
            mark_2: m2.into(),
            agreed_mark: agreed.into(),
            ..Default::default()
        };
        let mut marks = HashMap::from([
            (interim.id, status("70", "", "")),
            (poster.id, status("", "60", "")),
            (dissertation.id, status("66", "70", "")),
        ]);
        assert_eq!(marks[&interim.id].final_mark(Markers::Supervisor), Some(70.0));
        assert_eq!(marks[&poster.id].final_mark(Markers::Second), Some(60.0));
        assert_eq!(meng.weighted_mark(&marks), None, "the dissertation is not agreed yet");
        marks.get_mut(&dissertation.id).unwrap().suggest_agreed();
        assert!(!marks[&dissertation.id].marked(Markers::Both), "an average still to confirm");
        assert_eq!(meng.weighted_mark(&marks), Some(0.1 * 70.0 + 0.1 * 60.0 + 0.8 * 68.0));
        assert_eq!(meng.weights_off(), None);
        let mut odd = meng.clone();
        odd.courseworks[2].weight = Some(70);
        assert_eq!(odd.weights_off(), Some(90));
        odd.courseworks[0].weight = None;
        assert_eq!((odd.weights_off(), odd.weighted_mark(&marks)), (None, None), "not every weight is known");
    }

    #[test]
    fn marking_progress() {
        let settings = Settings::default();
        let modules = settings.modules_for("BEng").collect::<Vec<_>>();
        let second: Vec<&str> = settings.second_marked("BEng").iter().map(|(_, cw)| cw.title.as_str()).collect();
        assert_eq!(second, ["Poster", "Dissertation"], "MEC526 has no second marker");
        assert!(settings.second_marked("Sust").is_empty());
        let poster = modules[1].courseworks[0].id;
        let dissertation = modules[1].courseworks[1].id;
        let mut m = MarkingRecord { programme: "BEng".into(), ..Default::default() };
        assert_eq!(m.progress(&settings), (0, 2));
        m.coursework.insert(poster, CwStatus { mark_2: "64".into(), ..Default::default() });
        assert_eq!(m.progress(&settings), (1, 2));
        m.coursework.insert(dissertation, CwStatus { mark_1: "70".into(), mark_2: "55".into(), ..Default::default() });
        assert!(m.to_agree(&settings), "15 marks apart");
        let d = m.coursework.get_mut(&dissertation).unwrap();
        d.agreed_mark = "63".into();
        assert_eq!(m.progress(&settings), (2, 2));

        let mut report = MarkingRecord { kind: MarkingKind::Placement, ..Default::default() };
        assert_eq!(report.progress(&settings), (0, 1));
        report.report.mark_2 = "72".into();
        assert_eq!(report.progress(&settings), (1, 1));
        assert!(!report.to_agree(&settings), "marked by me alone");

        let posters = ["12", "#3", " 7 ", "", "B"].map(|n| MarkingRecord { poster_number: n.into(), ..Default::default() }.poster_order());
        assert_eq!(posters, [Some(12), Some(3), Some(7), None, None]);
    }

    #[test]
    fn a_reminder_that_is_up_can_be_put_off() {
        let mut db = Database::default();
        let mut p = ResearchGroup::PhdExternal.new_record();
        p.set_brazilian(true);
        p.brazil.qualification.deadline = Some(d(2027, 9, 1));
        db.students.push(Student { name: "Ana".into(), phd: Some(p), ..Default::default() });
        let id = db.students[0].id;
        // The qualifying exam reminds 3 months before: from 1 Jun 2027.
        let items = |db: &Database, today| -> Vec<(String, Option<(String, NaiveDate)>)> {
            db.attention(today).into_iter().map(|a| (a.message, a.later)).collect()
        };
        assert!(items(&db, d(2027, 5, 31)).is_empty());
        assert_eq!(
            items(&db, d(2027, 6, 1)),
            vec![("Ana – Qualifying exam due 2027-09-01".into(), Some(("qualification".into(), d(2027, 9, 1))))]
        );

        // Put off until 4 weeks before the deadline.
        let choices = later_choices(d(2027, 6, 1), d(2027, 9, 1));
        let (label, until) = choices.iter().find(|(label, _)| label.starts_with("4 weeks")).unwrap().clone();
        assert_eq!((label.as_str(), until), ("4 weeks before the deadline", d(2027, 8, 4)));
        assert!(db.remind_later(id, "qualification", until));
        assert!(items(&db, d(2027, 6, 2)).is_empty(), "quiet until then");
        assert_eq!(items(&db, d(2027, 8, 4)).len(), 1, "back on the day");
        // The calendar's reminder moves with it.
        let reminder = db.events().into_iter().find(|e| e.kind == EventKind::Reminder).unwrap();
        assert_eq!(reminder.date, d(2027, 8, 4));
        // Overdue items can't be put off.
        let overdue = db.attention(d(2027, 9, 2));
        assert_eq!((overdue[0].severity, overdue[0].later.is_some()), (Severity::Overdue, false));
        assert!(!db.remind_later(id, "nothing-like-this", until));
    }

    #[test]
    fn student_reminders_need_attention_and_can_be_put_off() {
        let today = d(2027, 3, 1);
        let mut db = Database::default();
        let mut s = Student { name: "Ana".into(), ..Default::default() };
        let mut soon = CustomStep::reminder();
        soon.title = "Ask about the ethics form".into();
        soon.milestone.deadline = Some(d(2027, 3, 5));
        let mut far = CustomStep::reminder();
        far.milestone.deadline = Some(d(2027, 3, 20));
        let mut past = CustomStep::reminder();
        past.title = "Send the letter".into();
        past.milestone.deadline = Some(d(2027, 2, 20));
        let mut done = past.clone();
        done.id = Uuid::new_v4();
        done.milestone.done = true;
        let key = soon.reminder_key();
        s.reminders = vec![soon, far, past, done];
        let id = s.id;
        db.students.push(s);

        let messages = |db: &Database| -> Vec<(Severity, String, bool)> {
            db.attention(today).into_iter().map(|a| (a.severity, a.message, a.later.is_some())).collect()
        };
        assert_eq!(
            messages(&db),
            vec![
                (Severity::Overdue, "Ana – Send the letter overdue (due 2027-02-20)".into(), false),
                (Severity::Pending, "Ana – Ask about the ethics form due 2027-03-05".into(), true),
            ]
        );
        // Put off to the day before: gone until then.
        assert!(db.remind_later(id, &key, d(2027, 3, 4)));
        assert_eq!(messages(&db).len(), 1);
        // A reminder with no name, on its day, is called "Reminder".
        let far = messages(&Database {
            students: vec![Student { reminders: vec![CustomStep { milestone: Milestone { deadline: Some(today), ..Default::default() }, ..CustomStep::reminder() }], ..Default::default() }],
            ..Default::default()
        });
        assert!(far[0].1.ends_with("Reminder due 2027-03-01"), "{far:?}");
        // 0 days before: on the day itself, not never.
        let on_the_day = CustomStep {
            remind: Lead { amount: 0, unit: LeadUnit::Days },
            milestone: Milestone { deadline: Some(d(2027, 3, 3)), ..Default::default() },
            ..CustomStep::reminder()
        };
        assert_eq!(on_the_day.shows_from(), Some(d(2027, 3, 3)));

        // Each is in the calendar on its date, done or not.
        let events: Vec<_> = db.events().into_iter().filter(|e| e.kind == EventKind::Reminder).collect();
        assert_eq!(events.len(), 4);
        assert!(events.iter().any(|e| e.title == "Ask about the ethics form – Ana" && e.date == d(2027, 3, 5)));
    }

    #[test]
    fn later_choices_fall_between_today_and_the_deadline() {
        let choices = later_choices(d(2027, 6, 1), d(2027, 6, 20));
        let dates: Vec<NaiveDate> = choices.iter().map(|(_, d)| *d).collect();
        assert_eq!(dates, vec![d(2027, 6, 6), d(2027, 6, 8), d(2027, 6, 13), d(2027, 6, 15)]);
        assert_eq!(choices[0].0, "2 weeks before the deadline");
        assert!(dates.windows(2).all(|w| w[0] < w[1]), "in order, each once");
        assert!(later_choices(d(2027, 6, 1), d(2027, 6, 2)).is_empty(), "no room left");
    }

    #[test]
    fn titles_and_dashboard_items_name_the_student_without_their_number() {
        let mut db = Database::default();
        let fyp = FypRecord { meetings: vec![Meeting { date: Some(d(2026, 10, 5)), ..Default::default() }], ..Default::default() };
        db.students.push(Student { name: "Bob Jones".into(), b_number: "B00999111".into(), fyp: Some(fyp), ..Default::default() });
        let events = db.events();
        assert!(events.iter().all(|e| !e.title.contains("B00999111")), "{events:?}");
        assert!(events.iter().any(|e| e.title == "BEng project meeting – Bob Jones"));
        assert!(db.cal_items(|_| true, false).iter().all(|i| !i.event.title.contains("B00999111")), "invite files too");
        assert_eq!(db.attention(d(2026, 10, 1))[0].message, "Bob Jones – no initial contact yet");
        // Without a name, the number is all there is.
        db.students[0].name.clear();
        assert_eq!(db.students[0].title_name(), "B00999111");
    }

    #[test]
    fn placement_students_follow_their_modules() {
        let settings = Settings::default();
        let placement = Student { placement: Some(PlacementRecord::default()), ..Default::default() };
        assert!(placement.follows_modules(&settings));
    }

    #[test]
    fn placement_visits_and_their_marks_have_deadlines() {
        let mut db = Database::default();
        db.settings.modules.push(Module {
            code: "EEE501".into(),
            applies_to: vec![PLACEMENT_MODULE.into()],
            visit_by: [Some(d(2026, 12, 4)), Some(d(2027, 4, 30))],
            visit_mark_by: [Some(d(2026, 12, 11)), None],
            ..Default::default()
        });
        let mut placement = PlacementRecord { enrolled: TriState::Yes, ..Default::default() };
        placement.visits[0].line_manager_attending = TriState::Yes;
        db.students.push(Student { name: "Pat".into(), placement: Some(placement), ..Default::default() });
        let items = |db: &Database, today| -> Vec<(Severity, String)> {
            db.attention(today).into_iter().map(|a| (a.severity, a.detail)).collect()
        };
        assert!(items(&db, d(2026, 11, 5)).is_empty(), "more than 4 weeks before");
        assert_eq!(items(&db, d(2026, 11, 6)), vec![(Severity::Pending, "visit 1 to be done by 2026-12-04, not booked yet".into())]);
        // Booked after the date it is due by.
        db.students[0].placement.as_mut().unwrap().visits[0].date = Some(d(2026, 12, 7));
        assert_eq!(items(&db, d(2026, 11, 6)), vec![(Severity::Pending, "visit 1 booked after it is due (by 2026-12-04)".into())]);
        db.students[0].placement.as_mut().unwrap().visits[0].date = Some(d(2026, 12, 1));
        assert!(items(&db, d(2026, 11, 6)).is_empty(), "booked in time");
        assert_eq!(items(&db, d(2026, 12, 5)), vec![(Severity::Overdue, "visit 1 not done (due by 2026-12-04)".into())]);
        // Done: its mark is due a week later, reminded 3 days before.
        db.students[0].placement.as_mut().unwrap().visits[0].completed = true;
        assert!(items(&db, d(2026, 12, 7)).is_empty());
        assert_eq!(items(&db, d(2026, 12, 8)), vec![(Severity::Pending, "Visit 1 to mark by 2026-12-11".into())]);
        assert_eq!(items(&db, d(2026, 12, 12)), vec![(Severity::Overdue, "Visit 1 not marked (due 2026-12-11)".into())]);
        db.students[0].placement.as_mut().unwrap().visits[0].mark = "65".into();
        assert!(items(&db, d(2026, 12, 12)).is_empty());

        // The dates are in the calendar, done once the visit is.
        let deadlines: Vec<(NaiveDate, bool)> =
            db.events().into_iter().filter(|e| e.kind == EventKind::Deadline).map(|e| (e.date, e.done)).collect();
        assert_eq!(deadlines, vec![(d(2026, 12, 4), true), (d(2027, 4, 30), false)]);

        // A new year moves them on with the other fixed dates.
        let labels: Vec<String> = db.fixed_dates().into_iter().map(|f| f.label).collect();
        assert!(labels.contains(&"EEE501 visit 1: to be done by".to_string()) && labels.contains(&"EEE501 visit 1: mark due".to_string()));
        let mut plan = db.new_year_plan();
        plan.fixed_dates = FixedDates::MoveOn;
        db.start_year(&plan);
        let m = db.settings.placement_modules().next().unwrap();
        assert_eq!(m.visit_by, [Some(d(2026, 12, 4) + YEAR_ON), Some(d(2027, 4, 30) + YEAR_ON)]);
        assert_eq!(m.visit_mark_by, [Some(d(2026, 12, 11) + YEAR_ON), None]);
    }

    #[test]
    fn an_extension_moves_the_marking_of_students_i_dont_supervise() {
        let mut db = Database::default();
        db.settings.msc_mark_by = Some(d(2027, 9, 10));
        db.students.push(Student {
            name: "Mo".into(),
            marking: Some(MarkingRecord { kind: MarkingKind::Msc, ..Default::default() }),
            ..Default::default()
        });
        let m = db.students[0].marking.as_mut().unwrap();
        m.extension_days = 14;
        assert_eq!(m.report_mark_by(&db.settings), Some(d(2027, 9, 24)));
        assert!(db.attention(d(2027, 9, 11)).is_empty(), "not due yet with the extension");

        // A project: a new deadline for a coursework moves its marks too.
        let mut settings = teaching();
        let dissertation = settings.modules_for("BEng").find(|m| m.code == "MEC528").unwrap().courseworks[1].id;
        for m in settings.modules.iter_mut().filter(|m| m.code == "MEC528" && m.applies_to.contains(&"BEng".to_string())) {
            m.courseworks[1].deadline = Some(d(2027, 5, 7));
            m.courseworks[1].mark_days = Some(10);
        }
        let mut record = MarkingRecord { programme: "BEng".into(), ..Default::default() };
        let (module, cw) = settings.second_marked("BEng").into_iter().find(|(_, cw)| cw.id == dissertation).unwrap();
        assert_eq!(settings.marking_deadline(module, cw, record.coursework.get(&cw.id)), Some(d(2027, 5, 21)));
        record.coursework.insert(dissertation, CwStatus { deadline_override: Some(d(2027, 5, 21)), ..Default::default() });
        assert_eq!(settings.marking_deadline(module, cw, record.coursework.get(&cw.id)), Some(d(2027, 6, 4)));
    }

    #[test]
    fn the_poster_list_is_in_poster_order() {
        let mut db = Database::default();
        db.settings.my_name = "Gabriel Machado".into();
        let marked = |name: &str, number: &str, poster: &str, course: &str| Student {
            name: name.into(),
            b_number: number.into(),
            course: course.into(),
            marking: Some(MarkingRecord {
                kind: MarkingKind::Project,
                programme: "MEng".into(),
                poster_number: poster.into(),
                supervisor_name: "Dr Smith".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        db.students.extend([
            marked("Zoe", "B003", "12", "BEng Mechanical Engineering"),
            marked("Amy", "B001", "", ""),
            marked("Raj", "B002", "#3", "BEng Mechanical Engineering"),
            Student { name: "Not marked".into(), ..Default::default() },
            Student { archived: true, ..marked("Old", "B000", "1", "") },
        ]);
        let t = db.poster_table(d(2027, 4, 20));
        assert_eq!(t.columns.iter().map(|c| c.heading.as_str()).collect::<Vec<_>>(), ["Poster", "B number", "Student", "Supervisor", "Course"]);
        let rows: Vec<[&str; 5]> = t.rows.iter().map(|r| [&*r[0], &*r[1], &*r[2], &*r[3], &*r[4]]).collect();
        assert_eq!(
            rows,
            [
                ["3", "B002", "Raj", "Dr Smith", "BEng Mechanical Engineering"],
                ["12", "B003", "Zoe", "Dr Smith", "BEng Mechanical Engineering"],
                ["", "B001", "Amy", "Dr Smith", "MEng (EEE840)"],
            ]
        );
        assert_eq!(t.subtitle, "Second marker: Gabriel Machado · 2026/27 · 3 posters");

        // A full list of six, as at a poster session. Set SUPERVISOR_PDF_OUT
        // to a file to look at it.
        db.students.retain(|s| s.name == "Not marked");
        for (name, number, poster, supervisor, course) in [
            ("Siobhán O'Neill", "B00912345", "14", "Dr Aoife McCann", "BEng Hons Mechanical Engineering"),
            ("Ciarán Doherty", "B00923456", "3", "Prof Mark Reid", "BEng Hons Mechanical Engineering"),
            ("Priya Raghunathan", "B00934567", "27", "Dr Aoife McCann", "MEng Mechanical Engineering"),
            ("Tomás Ferreira", "B00945678", "8", "Dr Laura Quinn", "BEng Hons Biomedical Engineering"),
            ("Hannah McAllister", "B00956789", "19", "Dr Stephen Kerr", "BEng Hons Mechanical Engineering"),
            ("Oluwaseun Adeyemi", "B00967890", "31", "Prof Mark Reid", "MEng Mechanical Engineering"),
        ] {
            let mut s = marked(name, number, poster, course);
            s.marking.as_mut().unwrap().supervisor_name = supervisor.into();
            db.students.push(s);
        }
        let t = db.poster_table(d(2027, 4, 20));
        assert_eq!(t.rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["3", "8", "14", "19", "27", "31"]);
        let pdf = crate::pdf::table(&t);
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 1"), "one page");
        if let Some(path) = std::env::var_os("SUPERVISOR_PDF_OUT") {
            std::fs::write(path, &pdf).unwrap();
        }
    }

    #[test]
    fn files_from_before_load_the_new_fields_empty() {
        let m: Milestone = serde_json::from_str(r#"{"deadline":"2027-09-01","done":false}"#).unwrap();
        assert_eq!(m.remind_from, None);
        let module: Module = serde_json::from_str(r#"{"code":"EEE501","applies_to":["Placement"]}"#).unwrap();
        assert_eq!((module.visit_by, module.visit_mark_by), ([None; 2], [None; 2]));
        let record: MarkingRecord = serde_json::from_str(r#"{"kind":"Msc"}"#).unwrap();
        assert_eq!(record.extension_days, 0);
        let settings: Settings = serde_json::from_str("{}").unwrap();
        assert!(!settings.start_private);
    }
}

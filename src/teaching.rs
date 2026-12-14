//! My Teaching: the modules I teach, their coursework and exams, and when my
//! marks and feedback for them are due.
//!
//! Marks and feedback are due 20 working days after the deadline (or the
//! exam), by the university's regulations: weekends and the vacations in
//! Settings are left out, while a week without lectures is worked.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{
    Attention, Event, EventKind, FixedDates, MARKING_WORKING_DAYS, Platform, Semester, Settings, Severity, YEAR_ON,
};

/// What is marked: coursework handed in by a deadline, or an exam.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AssessmentKind {
    #[default]
    Coursework,
    Exam,
}

impl AssessmentKind {
    pub const ALL: [AssessmentKind; 2] = [AssessmentKind::Coursework, AssessmentKind::Exam];

    pub fn label(self) -> &'static str {
        match self {
            AssessmentKind::Coursework => "Coursework",
            AssessmentKind::Exam => "Exam",
        }
    }

    /// What its date is.
    pub fn date_label(self) -> &'static str {
        match self {
            AssessmentKind::Coursework => "Deadline",
            AssessmentKind::Exam => "Exam date",
        }
    }
}

/// A coursework or exam of a module I teach.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Assessment {
    pub id: Uuid,
    pub kind: AssessmentKind,
    pub title: String,
    /// The submission deadline, or the day of the exam.
    pub date: Option<NaiveDate>,
    /// Share of the module mark, in percent, when known.
    pub weight: Option<u8>,
    /// Marks and feedback are due this many working days after `date`.
    pub mark_days: u8,
    /// Marks are due on this date instead (an exam board's, say).
    pub mark_by: Option<NaiveDate>,
    /// Scripts or submissions to mark, when known.
    pub scripts: Option<u32>,
    /// How many of them are marked.
    pub marked: u32,
    /// Marks and feedback are returned.
    pub done: bool,
    pub notes: String,
}

impl Default for Assessment {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            kind: AssessmentKind::Coursework,
            title: String::new(),
            date: None,
            weight: None,
            mark_days: MARKING_WORKING_DAYS,
            mark_by: None,
            scripts: None,
            marked: 0,
            done: false,
            notes: String::new(),
        }
    }
}

/// Where the marking of an assessment is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkingState {
    /// Marks and feedback returned.
    Done,
    /// No date yet, so no marking deadline.
    NoDate,
    /// The work isn't in yet (or the exam hasn't happened): it comes in on
    /// `on`, and marks will be due `due`.
    Upcoming { on: NaiveDate, due: NaiveDate },
    /// Marking: `left` working days until marks are due `due`.
    Marking { due: NaiveDate, left: i64 },
    /// Marks were due `due`, `late` working days ago.
    Overdue { due: NaiveDate, late: i64 },
}

impl Assessment {
    pub fn new(kind: AssessmentKind) -> Self {
        let title = match kind {
            AssessmentKind::Coursework => "Coursework",
            AssessmentKind::Exam => "Exam",
        };
        Self { kind, title: title.into(), ..Default::default() }
    }

    /// The title, or what it is when it has none.
    pub fn name(&self) -> &str {
        match self.title.trim() {
            "" => self.kind.label(),
            title => title,
        }
    }

    /// When marks and feedback are due: the date set, or so many working
    /// days after the deadline or exam.
    pub fn marks_due(&self, settings: &Settings) -> Option<NaiveDate> {
        self.mark_by.or_else(|| Some(settings.working_days_after(self.date?, self.mark_days)))
    }

    /// Marked so far, as a fraction, when the number of scripts is known.
    pub fn progress(&self) -> Option<f32> {
        let scripts = self.scripts.filter(|n| *n > 0)?;
        Some((self.marked.min(scripts) as f32) / scripts as f32)
    }

    pub fn state(&self, settings: &Settings, today: NaiveDate) -> MarkingState {
        if self.done {
            return MarkingState::Done;
        }
        let Some(due) = self.marks_due(settings) else {
            return MarkingState::NoDate;
        };
        match self.date {
            Some(on) if on > today => MarkingState::Upcoming { on, due },
            _ if due < today => MarkingState::Overdue { due, late: settings.working_days_between(due, today) },
            _ => MarkingState::Marking { due, left: settings.working_days_between(today, due) },
        }
    }

    /// Anything recorded beyond the defaults, so removing it should ask.
    pub fn has_records(&self) -> bool {
        self.date.is_some() || self.mark_by.is_some() || self.marked > 0 || self.done || !self.notes.trim().is_empty()
    }
}

/// A module I teach, with its coursework and exams.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct TaughtModule {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub semester: Semester,
    pub assessments: Vec<Assessment>,
    pub notes: String,
}

impl Default for TaughtModule {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            code: String::new(),
            name: String::new(),
            semester: Semester::S1,
            assessments: Vec::new(),
            notes: String::new(),
        }
    }
}

impl TaughtModule {
    /// "EEE123 – Signals", or whichever of the two is set.
    pub fn title(&self) -> String {
        match (self.code.trim(), self.name.trim()) {
            ("", "") => "New module".into(),
            (code, "") => code.into(),
            ("", name) => name.into(),
            (code, name) => format!("{code} – {name}"),
        }
    }

    /// The code, or the name if it has no code: for short labels.
    pub fn short(&self) -> &str {
        match (self.code.trim(), self.name.trim()) {
            ("", "") => "Module",
            ("", name) => name,
            (code, _) => code,
        }
    }

    /// The weights add up to this, when every assessment has one and they
    /// don't make 100%.
    pub fn weights_off(&self) -> Option<u32> {
        let weights: Option<Vec<u8>> = self.assessments.iter().map(|a| a.weight).collect();
        let sum: u32 = weights?.iter().map(|&w| u32::from(w)).sum();
        (!self.assessments.is_empty() && sum != 100).then_some(sum)
    }
}

/// An assessment still to mark, with its module, for the list of what is
/// due across all modules.
pub struct DueItem<'a> {
    pub module: &'a TaughtModule,
    pub assessment: &'a Assessment,
    pub state: MarkingState,
}

impl DueItem<'_> {
    pub fn due(&self) -> Option<NaiveDate> {
        match self.state {
            MarkingState::Upcoming { due, .. } | MarkingState::Marking { due, .. } | MarkingState::Overdue { due, .. } => Some(due),
            MarkingState::Done | MarkingState::NoDate => None,
        }
    }
}

/// The assessments not yet marked that have a marking deadline, soonest
/// due first.
pub fn still_to_mark<'a>(modules: &'a [TaughtModule], settings: &Settings, today: NaiveDate) -> Vec<DueItem<'a>> {
    let mut out: Vec<DueItem<'a>> = modules
        .iter()
        .flat_map(|m| m.assessments.iter().map(move |a| (m, a)))
        .map(|(module, assessment)| DueItem { module, assessment, state: assessment.state(settings, today) })
        .filter(|item| item.due().is_some())
        .collect();
    out.sort_by_key(|item| item.due());
    out
}

/// "EEE123 Coursework 1".
fn what(module: &TaughtModule, a: &Assessment) -> String {
    format!("{} {}", module.short(), a.name())
}

/// Calendar items: each deadline or exam, and the day its marks are due.
/// They belong to no student.
pub fn events(modules: &[TaughtModule], settings: &Settings, out: &mut Vec<Event>) {
    let event = |uid: String, date: NaiveDate, title: String, done: bool| Event {
        uid,
        student_id: Uuid::nil(),
        date,
        time: None,
        kind: EventKind::Teaching,
        title,
        done,
        online: false,
        platform: Platform::Teams,
        link: String::new(),
        location: String::new(),
        series: None,
        cancelled: false,
    };
    for m in modules {
        for a in &m.assessments {
            let what = what(m, a);
            if let Some(date) = a.date {
                let title = match a.kind {
                    AssessmentKind::Coursework => format!("{what} due"),
                    AssessmentKind::Exam if a.title.to_lowercase().contains("exam") => what.clone(),
                    AssessmentKind::Exam => format!("{what} exam"),
                };
                out.push(event(format!("teach-{}", a.id), date, title, a.done));
            }
            if let Some(due) = a.marks_due(settings) {
                out.push(event(format!("teach-marks-{}", a.id), due, format!("{what}: marks and feedback due"), a.done));
            }
        }
    }
}

/// Dashboard items: marking whose deadline is near or past.
pub fn attention(modules: &[TaughtModule], settings: &Settings, today: NaiveDate, out: &mut Vec<Attention>) {
    for m in modules {
        for a in &m.assessments {
            if a.done || a.date.is_some_and(|d| d > today) {
                continue;
            }
            let Some(by) = a.marks_due(settings) else { continue };
            let Some(severity) = settings.marking_alert(by, today) else { continue };
            let what = what(m, a);
            let message = match severity {
                Severity::Overdue => format!("{what}: marks and feedback overdue (due {by})"),
                Severity::Pending => format!("{what}: marks and feedback due {by}"),
            };
            out.push(Attention { student_id: Uuid::nil(), severity, message: message.clone(), detail: message, later: None });
        }
    }
}

/// The dates of my teaching to review when a new year starts.
pub fn fixed_dates(modules: &[TaughtModule]) -> Vec<(String, NaiveDate)> {
    let mut out = Vec::new();
    for m in modules {
        for a in &m.assessments {
            let what = what(m, a);
            if let Some(date) = a.date {
                out.push((format!("{what}: {}", a.kind.date_label().to_lowercase()), date));
            }
            if let Some(date) = a.mark_by {
                out.push((format!("{what}: marks due"), date));
            }
        }
    }
    out
}

/// A new year: the modules stay, their dates move on (or are cleared or
/// kept), and the marking starts again.
pub fn start_year(modules: &mut [TaughtModule], fixed: FixedDates) {
    let change = |date: &mut Option<NaiveDate>| match fixed {
        FixedDates::MoveOn => *date = date.map(|d| d + YEAR_ON),
        FixedDates::Clear => *date = None,
        FixedDates::Keep => {}
    };
    for a in modules.iter_mut().flat_map(|m| m.assessments.iter_mut()) {
        change(&mut a.date);
        change(&mut a.mark_by);
        a.marked = 0;
        a.done = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Break, BreakKind, Database};

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    fn settings() -> Settings {
        Settings {
            sem1_start: Some(d(2026, 9, 21)),
            sem2_start: Some(d(2027, 1, 25)),
            breaks: vec![
                Break::new("Christmas vacation", d(2026, 12, 14), d(2027, 1, 1), BreakKind::Vacation),
                Break::new("Reading week", d(2026, 11, 2), d(2026, 11, 6), BreakKind::NoLectures),
            ],
            ..Default::default()
        }
    }

    fn module() -> TaughtModule {
        TaughtModule {
            code: "EEE123".into(),
            name: "Signals".into(),
            assessments: vec![
                Assessment { title: "Lab report".into(), date: Some(d(2026, 11, 27)), weight: Some(30), ..Default::default() },
                Assessment { kind: AssessmentKind::Exam, title: "Exam".into(), date: Some(d(2027, 1, 14)), weight: Some(70), ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn marks_are_due_20_working_days_on_with_the_vacation_left_out() {
        let s = settings();
        let m = module();
        // Fri 27 Nov: 10 working days to 11 Dec, the vacation, then 10 more from 4 Jan.
        assert_eq!(m.assessments[0].marks_due(&s), Some(d(2027, 1, 15)));
        assert_eq!(m.assessments[1].marks_due(&s), Some(d(2027, 2, 11)));
        // A deadline on a Sunday counts from the Monday.
        let sunday = Assessment { date: Some(d(2026, 10, 11)), ..Default::default() };
        assert_eq!(sunday.marks_due(&s), Some(d(2026, 11, 9)), "reading week is worked");
        // A date of its own wins.
        let board = Assessment { mark_by: Some(d(2027, 2, 1)), ..m.assessments[1].clone() };
        assert_eq!(board.marks_due(&s), Some(d(2027, 2, 1)));
        assert_eq!(Assessment::default().marks_due(&s), None);
        assert_eq!(m.weights_off(), None);
    }

    #[test]
    fn the_state_follows_the_dates_in_working_days() {
        let s = settings();
        let mut a = module().assessments[0].clone();
        assert_eq!(a.state(&s, d(2026, 11, 20)), MarkingState::Upcoming { on: d(2026, 11, 27), due: d(2027, 1, 15) });
        assert_eq!(a.state(&s, d(2027, 1, 11)), MarkingState::Marking { due: d(2027, 1, 15), left: 4 });
        assert_eq!(a.state(&s, d(2027, 1, 15)), MarkingState::Marking { due: d(2027, 1, 15), left: 0 });
        assert_eq!(a.state(&s, d(2027, 1, 18)), MarkingState::Overdue { due: d(2027, 1, 15), late: 1 });
        a.done = true;
        assert_eq!(a.state(&s, d(2027, 1, 18)), MarkingState::Done);
        assert_eq!(Assessment::default().state(&s, d(2027, 1, 18)), MarkingState::NoDate);
        a.scripts = Some(40);
        a.marked = 10;
        assert_eq!(a.progress(), Some(0.25));
    }

    #[test]
    fn marking_due_shows_on_the_dashboard_and_in_the_calendar() {
        let mut db = Database { settings: settings(), teaching: vec![module()], ..Default::default() };
        let items = |db: &Database, today| -> Vec<(Severity, String)> {
            db.attention(today).into_iter().filter(|a| a.student_id.is_nil()).map(|a| (a.severity, a.message)).collect()
        };
        assert!(items(&db, d(2027, 1, 11)).is_empty(), "4 days before");
        assert_eq!(
            items(&db, d(2027, 1, 12)),
            vec![(Severity::Pending, "EEE123 Lab report: marks and feedback due 2027-01-15".into())]
        );
        assert_eq!(
            items(&db, d(2027, 1, 16)),
            vec![(Severity::Overdue, "EEE123 Lab report: marks and feedback overdue (due 2027-01-15)".into())]
        );
        db.teaching[0].assessments[0].done = true;
        assert!(items(&db, d(2027, 1, 16)).is_empty());

        let titles: Vec<(NaiveDate, String)> = db
            .events()
            .into_iter()
            .filter(|e| e.kind == EventKind::Teaching)
            .map(|e| (e.date, e.title))
            .collect();
        assert_eq!(
            titles,
            [
                (d(2026, 11, 27), "EEE123 Lab report due".to_string()),
                (d(2027, 1, 14), "EEE123 Exam".to_string()),
                (d(2027, 1, 15), "EEE123 Lab report: marks and feedback due".to_string()),
                (d(2027, 2, 11), "EEE123 Exam: marks and feedback due".to_string()),
            ]
        );
        let due = still_to_mark(&db.teaching, &db.settings, d(2027, 1, 16));
        assert_eq!(due.len(), 1, "the lab report is done");
        assert_eq!(due[0].due(), Some(d(2027, 2, 11)));
    }

    #[test]
    fn a_new_year_moves_the_dates_on_and_starts_the_marking_again() {
        let mut db = Database { settings: settings(), teaching: vec![module()], ..Default::default() };
        db.teaching[0].assessments[0].done = true;
        db.teaching[0].assessments[0].marked = 30;
        db.teaching[0].assessments[1].mark_by = Some(d(2027, 2, 1));
        assert_eq!(db.fixed_dates().len(), 3);
        let mut plan = db.new_year_plan();
        plan.fixed_dates = FixedDates::MoveOn;
        db.start_year(&plan);
        let a = &db.teaching[0].assessments;
        assert_eq!(a[0].date, Some(d(2027, 11, 26)));
        assert_eq!(a[1].mark_by, Some(d(2028, 1, 31)));
        assert!(!a[0].done && a[0].marked == 0);
    }
}

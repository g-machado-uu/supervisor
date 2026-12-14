//! Demo data for presentations: an encrypted data file full of fictional
//! students, spreadsheets to import more, and calendar files to import.
//!
//! ```sh
//! cargo test --release demo::generate -- --ignored --nocapture
//! ```
//!
//! Environment variables:
//! - `DEMO_DIR`: where to write (default `demo/` in the project).
//! - `DEMO_DATE`: the day of the presentation, `YYYY-MM-DD` (default today).
//!   Meetings, deadlines and reminders are placed around it.
//!
//! Every person, number and email address is made up; emails use the
//! reserved `example.ac.uk` and `example.com` domains so nothing can reach
//! a real inbox.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use chrono::{Datelike, Days, NaiveDate, NaiveTime, Weekday};
use uuid::Uuid;

use crate::model::*;
use crate::storage::Vault;

pub const PASSWORD: &str = "demo password 2026";
const MY_NAME: &str = "Dr Alex Morgan";
const MY_EMAIL: &str = "a.morgan@example.ac.uk";
const DOMAIN: &str = "example.ac.uk";

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn at(h: u32, m: u32) -> Option<NaiveTime> {
    NaiveTime::from_hms_opt(h, m, 0)
}

/// Days from the demo day; negative is before it.
struct Clock(NaiveDate);

impl Clock {
    fn d(&self, days: i64) -> NaiveDate {
        if days >= 0 {
            self.0 + Days::new(days as u64)
        } else {
            self.0 - Days::new((-days) as u64)
        }
    }

    /// The `weekday` on or after `days` from the demo day.
    fn next(&self, days: i64, weekday: Weekday) -> NaiveDate {
        let mut day = self.d(days);
        while day.weekday() != weekday {
            day = day.succ_opt().unwrap();
        }
        day
    }
}

fn student_email(name: &str) -> String {
    let mut parts = name.split_whitespace();
    let first = parts.next().unwrap_or_default();
    let last = parts.last().unwrap_or(first);
    let clean = |s: &str| s.chars().filter(char::is_ascii_alphabetic).collect::<String>().to_lowercase();
    format!("{}-{}@{DOMAIN}", clean(last), clean(first).chars().next().unwrap_or('x'))
}

fn person(b: &str, name: &str, course: &str) -> Student {
    Student {
        b_number: b.into(),
        name: name.into(),
        email: student_email(name),
        course: course.into(),
        ..Default::default()
    }
}

fn meeting(date: NaiveDate, time: Option<NaiveTime>, held: bool, notes: &str) -> Meeting {
    Meeting { date: Some(date), time, held, notes: notes.into(), ..Default::default() }
}

fn online(m: Meeting, platform: Platform, link: &str) -> Meeting {
    Meeting { online: true, platform, link: link.into(), ..m }
}

fn room(m: Meeting, room: &str) -> Meeting {
    Meeting { location: room.into(), ..m }
}

fn weekly(m: Meeting, every_weeks: u8, until: Option<NaiveDate>, exceptions: Vec<Occurrence>) -> Meeting {
    Meeting { repeat: Some(Repeat { every_weeks, until, exceptions }), ..m }
}

fn done(deadline: NaiveDate, on: NaiveDate) -> Milestone {
    Milestone { deadline: Some(deadline), done: true, done_on: Some(on), remind_from: None }
}

fn due(deadline: NaiveDate) -> Milestone {
    Milestone { deadline: Some(deadline), ..Default::default() }
}

fn marked(on: NaiveDate, m1: &str, m2: &str, agreed: &str) -> CwStatus {
    CwStatus {
        submitted: true,
        submitted_on: Some(on),
        mark_1: m1.into(),
        mark_2: m2.into(),
        agreed_mark: agreed.into(),
        ..Default::default()
    }
}

fn submitted(on: NaiveDate) -> CwStatus {
    CwStatus { submitted: true, submitted_on: Some(on), ..Default::default() }
}

fn slots(list: &[(u8, u8)]) -> Vec<BusySlot> {
    let mut v: Vec<BusySlot> = list.iter().map(|&(day, hour)| BusySlot { day, hour }).collect();
    v.sort();
    v
}

/// The coursework of `module` (by code and course) titled `title`.
fn cw(settings: &Settings, code: &str, programme: &str, title: &str) -> Uuid {
    settings
        .modules
        .iter()
        .filter(|m| m.code == code && m.applies_to.iter().any(|p| p == programme))
        .flat_map(|m| &m.courseworks)
        .find(|c| c.title == title)
        .unwrap_or_else(|| panic!("{code} {programme} {title}"))
        .id
}

fn settings(c: &Clock) -> Settings {
    // The academic year the demo day falls in.
    let y = if c.0.month() >= 9 { c.0.year() } else { c.0.year() - 1 };
    let monday_of = |d: NaiveDate| d - Days::new(u64::from(d.weekday().num_days_from_monday()));
    let sem1 = monday_of(date(y, 9, 21));
    let sem2 = monday_of(date(y + 1, 1, 27));
    let week = |start: NaiveDate, n: u64, day: u64| start + Days::new(7 * n + day);
    let mut s = Settings {
        academic_year: format!("{y}/{:02}", (y + 1) % 100),
        sem1_start: Some(sem1),
        sem2_start: Some(sem2),
        // After semester 1's 12 weeks; after week 8 of semester 2; after its week 12.
        breaks: vec![
            Break::new("Christmas vacation", week(sem1, 12, 0), week(sem1, 14, 4), BreakKind::Vacation),
            Break::new("Easter vacation", week(sem2, 8, 0), week(sem2, 9, 4), BreakKind::Vacation),
            Break::new("Revision week", week(sem2, 14, 1), week(sem2, 14, 4), BreakKind::NoLectures),
        ],
        summer_start: Some(week(sem2, 18, 0)),
        summer_end: Some(week(sem2, 32, 4)),
        my_name: MY_NAME.into(),
        my_email: MY_EMAIL.into(),
        teams_link: "https://teams.microsoft.com/l/meetup-join/demo-office-hours".into(),
        upcoming_days: 21,
        msc_mark_by: Some(c.d(12)),
        placement_report_mark_by: Some(c.d(2)),
        ..Default::default()
    };
    for m in &mut s.modules {
        for cw in &mut m.courseworks {
            match (m.code.as_str(), cw.title.as_str()) {
                ("MEC526", "Coursework 2") => {
                    cw.deadline = Some(c.d(4));
                }
                ("MEC528", "Poster") => {
                    cw.deadline = Some(date(y + 1, 4, 21));
                    cw.mark_by = Some(date(y + 1, 4, 23));
                }
                ("MEC528", "Dissertation") => {
                    cw.deadline = Some(date(y + 1, 5, 5));
                }
                ("EEE840" | "EEE802", "Interim report") => {
                    cw.deadline = Some(c.d(-7));
                    cw.mark_by = Some(c.d(1));
                }
                ("EEE840" | "EEE802", "Poster") => {
                    cw.deadline = Some(date(y + 1, 4, 21));
                    cw.mark_by = Some(date(y + 1, 4, 23));
                }
                ("EEE840" | "EEE802", "Dissertation") => {
                    cw.deadline = Some(date(y + 1, 5, 12));
                }
                _ => {}
            }
        }
    }
    s.modules.push(Module {
        code: "ENG590".into(),
        name: "Industrial Placement".into(),
        semester: Semester::FullYear,
        applies_to: vec![PLACEMENT_MODULE.into()],
        visit_by: [Some(c.d(11)), Some(date(y + 1, 5, 14))],
        visit_mark_by: [Some(c.d(32)), Some(date(y + 1, 5, 28))],
        ..Default::default()
    });
    s
}

fn students(c: &Clock, s: &Settings) -> Vec<Student> {
    let placement_module = s.placement_modules().next().map(|m| m.id);
    let mec526_1 = cw(s, "MEC526", "BEng", "Coursework 1");
    let mec526_2 = cw(s, "MEC526", "BEng", "Coursework 2");
    let meng_interim = cw(s, "EEE840", "MEng", "Interim report");
    let de_interim = cw(s, "EEE802", "MEngGermany", "Interim report");
    let mec528_poster = cw(s, "MEC528", "BEng", "Poster");
    let eee840_poster = cw(s, "EEE840", "MEng", "Poster");
    let cw1_due = s.sem1_start.unwrap() + Days::new(7 * 7);
    let sem1_end = s.teaching_end(Semester::S1).unwrap();
    let teams = |id: &str| format!("https://teams.microsoft.com/l/meetup-join/demo-{id}");

    let mut out = Vec::new();

    // ---------------- Final-year projects (BEng) ----------------
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "BEng".into(),
            project_title: "Topology-optimised drone arm for additive manufacture".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-75)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-74)),
            second_marker_name: "Dr Ruth Okafor".into(),
            second_marker_email: "r.okafor@example.ac.uk".into(),
            poster_number: "P-14".into(),
            meetings: vec![
                room(meeting(c.d(-70), at(10, 0), true, "Agreed scope and Gantt chart."), "MG.201"),
                room(
                    weekly(
                        meeting(c.next(-56, Weekday::Tue), at(10, 0), false, ""),
                        2,
                        Some(sem1_end),
                        vec![Occurrence {
                            planned: c.next(-14, Weekday::Tue),
                            cancelled: true,
                            notes: "Student unwell".into(),
                            ..Default::default()
                        }],
                    ),
                    "MG.201",
                ),
            ],
            coursework: HashMap::from([
                (mec526_1, marked(cw1_due, "68", "", "68")),
                (mec526_2, CwStatus::default()),
            ]),
            ..Default::default()
        }),
        advisee: Some(AdviseeRecord {
            year: Some(StudyYear::Fourth),
            s1: SemesterContact {
                contacted_on: Some(c.d(-60)),
                reply: ReplyStatus::Replied,
                replied_on: Some(c.d(-58)),
                meetings: vec![meeting(c.d(-49), at(15, 0), true, "Settling in well; considering a Master's.")],
            },
            ..Default::default()
        }),
        timetable: Timetable { s1: slots(&[(0, 9), (0, 10), (2, 14), (2, 15), (3, 11)]), s2: vec![] },
        ..person("B00912345", "Aisha Khan", "BEng Mechanical Engineering")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "BEng".into(),
            project_title: "Low-cost vibration monitoring for small wind turbines".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-75)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-70)),
            second_marker_name: "Prof. Daniel Brennan".into(),
            second_marker_email: "d.brennan@example.ac.uk".into(),
            poster_number: "P-03".into(),
            meetings: vec![online(
                weekly(meeting(c.next(-49, Weekday::Thu), at(14, 0), false, ""), 1, Some(sem1_end), vec![]),
                Platform::Teams,
                &teams("odonnell"),
            )],
            // Coursework 1 submitted but not marked: overdue on the dashboard.
            coursework: HashMap::from([(mec526_1, submitted(cw1_due))]),
            ..Default::default()
        }),
        rar: true,
        rar_notes: "Extra time (25%) in assessments. Prefers written feedback after meetings.".into(),
        ..person("B00923456", "Conor O'Donnell", "BEng Mechanical Engineering")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "BEng".into(),
            project_title: "Machine-learning prediction of weld quality".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-20)),
            reply: ReplyStatus::Awaiting,
            second_marker_name: "Dr Ruth Okafor".into(),
            second_marker_email: "r.okafor@example.ac.uk".into(),
            coursework: HashMap::from([(
                mec526_1,
                CwStatus { deadline_override: Some(cw1_due + Days::new(14)), notes: "Extension: 2 weeks (EC).".into(), ..Default::default() },
            )]),
            ..Default::default()
        }),
        modules: PendingModules {
            s1: SemesterModules {
                check: ModulesCheck::Pending,
                failed: vec![
                    FailedModule {
                        code: "MEC311".into(),
                        name: "Thermofluids".into(),
                        component: FailedComponent::Ex,
                        ex_mark: "34".into(),
                        ..Default::default()
                    },
                    FailedModule {
                        code: "MEC322".into(),
                        name: "Stress Analysis".into(),
                        component: FailedComponent::CwEx,
                        cw_mark: "38".into(),
                        ex_mark: "29".into(),
                        ..Default::default()
                    },
                ],
            },
            ..Default::default()
        },
        ..person("B00934567", "Mateusz Nowak", "BEng Mechanical Engineering")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "BEng".into(),
            project_title: "Design of a passive prosthetic ankle".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-30)),
            reply: ReplyStatus::NoReply,
            ..Default::default()
        }),
        ..person("B00945678", "Grace Adeyemi", "BEng Biomedical Engineering")
    });

    // ---------------- Final-year projects (MEng) ----------------
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "MEng".into(),
            project_title: "Digital twin of a battery pack cooling loop".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-80)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-79)),
            second_marker_name: "Dr Ruth Okafor".into(),
            second_marker_email: "r.okafor@example.ac.uk".into(),
            meetings: vec![room(
                weekly(meeting(c.next(-60, Weekday::Mon), at(11, 0), false, ""), 1, Some(sem1_end), vec![]),
                "MF.112",
            )],
            // Interim report submitted; marks due tomorrow.
            coursework: HashMap::from([(meng_interim, submitted(c.d(-7)))]),
            ..Default::default()
        }),
        timetable: Timetable { s1: slots(&[(0, 11), (1, 9), (1, 10), (3, 14), (3, 15), (4, 9)]), s2: vec![] },
        ..person("B00956789", "Hannah McCartney", "MEng Mechanical Engineering")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "MEng".into(),
            project_title: "Robust control of a two-wheeled balancing robot".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-80)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-77)),
            second_marker_name: "Prof. Daniel Brennan".into(),
            second_marker_email: "d.brennan@example.ac.uk".into(),
            coursework: HashMap::from([(meng_interim, marked(c.d(-8), "72", "", "72"))]),
            ..Default::default()
        }),
        ..person("B00967890", "Ravi Patel", "MEng Electrical Engineering")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "MEngGermany".into(),
            project_title: "Hydrogen embrittlement in pipeline steels".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-60)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-59)),
            meetings: vec![online(
                weekly(meeting(c.next(-42, Weekday::Fri), at(9, 0), false, ""), 2, Some(sem1_end), vec![]),
                Platform::Zoom,
                "https://zoom.us/j/0000000001",
            )],
            coursework: HashMap::from([(de_interim, submitted(c.d(-6)))]),
            ..Default::default()
        }),
        ..person("B00978901", "Lena Schmidt", "MEng Mechanical Engineering (Germany)")
    });

    // ---------------- SUST ----------------
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "Sust".into(),
            project_title: "Finite element study of a composite bicycle frame".into(),
            initial_contact: true,
            initial_contact_on: Some(c.d(-40)),
            reply: ReplyStatus::Replied,
            replied_on: Some(c.d(-38)),
            sust_email: "wei.li@sust.example.com".into(),
            second_marker_name: "Prof. Zhang Hui (SUST)".into(),
            second_marker_email: "zhang.hui@sust.example.com".into(),
            ..Default::default()
        }),
        ..person("SUST-2026-014", "Li Wei", "BEng (SUST)")
    });
    out.push(Student {
        fyp: Some(FypRecord {
            programme: "Sust".into(),
            project_title: "Solar-thermal water heater performance".into(),
            initial_contact: false,
            sust_email: "yuting.chen@sust.example.com".into(),
            ..Default::default()
        }),
        ..person("SUST-2026-022", "Chen Yuting", "BEng (SUST)")
    });

    // ---------------- Placement ----------------
    let enrol = |yes| if yes { TriState::Yes } else { TriState::Unknown };
    out.push(Student {
        placement: Some(PlacementRecord {
            company: "Harland Aerostructures Ltd".into(),
            professional_email: "ciara.doyle@harland.example.com".into(),
            line_manager_name: "James Smith".into(),
            line_manager_email: "james.smith@harland.example.com".into(),
            visits: [
                Visit {
                    request_sent: Some(c.d(-10)),
                    response: ReplyStatus::Replied,
                    responded_on: Some(c.d(-8)),
                    date: Some(c.d(2)),
                    time: at(11, 0),
                    line_manager_attending: TriState::Yes,
                    ..Default::default()
                },
                Visit { mode: VisitMode::FaceToFace, ..Default::default() },
            ],
            enrolled: enrol(true),
            module: placement_module,
            ..Default::default()
        }),
        ..person("B00876543", "Ciara Doyle", "BEng Mechanical Engineering")
    });
    out.push(Student {
        placement: Some(PlacementRecord {
            company: "Lough Energy Systems".into(),
            professional_email: "o.byrne@loughenergy.example.com".into(),
            line_manager_name: "Fiona Walsh".into(),
            visits: [
                Visit {
                    request_sent: Some(c.d(-12)),
                    response: ReplyStatus::Awaiting,
                    ..Default::default()
                },
                Visit::default(),
            ],
            enrolled: enrol(false),
            module: placement_module,
            ..Default::default()
        }),
        ..person("B00865432", "Oisin Byrne", "BEng Electrical Engineering")
    });
    out.push(Student {
        placement: Some(PlacementRecord {
            company: "Meridian Medical Devices".into(),
            professional_email: "s.ahmed@meridian.example.com".into(),
            line_manager_name: "Dr Paul Greer".into(),
            line_manager_email: "paul.greer@meridian.example.com".into(),
            visits: [
                Visit {
                    request_sent: Some(c.d(-40)),
                    response: ReplyStatus::Replied,
                    responded_on: Some(c.d(-38)),
                    date: Some(c.d(-21)),
                    time: at(14, 0),
                    line_manager_attending: TriState::Yes,
                    completed: true,
                    notes: "Excellent progress; leading a verification test plan.".into(),
                    mark: "74".into(),
                    ..Default::default()
                },
                Visit { mode: VisitMode::FaceToFace, ..Default::default() },
            ],
            enrolled: enrol(true),
            module: placement_module,
            ..Default::default()
        }),
        ..person("B00854321", "Sara Ahmed", "BEng Biomedical Engineering")
    });
    out.push(Student {
        placement: Some(PlacementRecord {
            company: "Causeway Rail Engineering".into(),
            line_manager_name: "Mark Allen".into(),
            enrolled: enrol(false),
            module: placement_module,
            ..Default::default()
        }),
        ..person("B00843210", "Jack Kerr", "MEng Mechanical Engineering")
    });

    // ---------------- Advisees ----------------
    out.push(Student {
        advisee: Some(AdviseeRecord {
            year: Some(StudyYear::First),
            s1: SemesterContact {
                contacted_on: Some(c.d(-21)),
                reply: ReplyStatus::NoReply,
                ..Default::default()
            },
            ..Default::default()
        }),
        ..person("B00765432", "Sean O'Neill", "BEng Electrical Engineering")
    });
    out.push(Student {
        advisee: Some(AdviseeRecord {
            year: Some(StudyYear::First),
            s1: SemesterContact {
                contacted_on: Some(c.d(-21)),
                reply: ReplyStatus::Replied,
                replied_on: Some(c.d(-20)),
                meetings: vec![online(
                    meeting(c.d(1), at(13, 0), false, ""),
                    Platform::Teams,
                    &teams("fernandes"),
                )],
            },
            ..Default::default()
        }),
        timetable: Timetable { s1: slots(&[(1, 12), (1, 13), (3, 9), (3, 10)]), s2: vec![] },
        ..person("B00754321", "Beatriz Fernandes", "BEng Mechanical Engineering")
    });
    out.push(Student {
        advisee: Some(AdviseeRecord {
            year: Some(StudyYear::Second),
            s1: SemesterContact {
                contacted_on: Some(c.d(-21)),
                reply: ReplyStatus::Replied,
                replied_on: Some(c.d(-19)),
                meetings: vec![room(meeting(c.d(-14), at(12, 0), true, "Worried about maths; referred to the Maths Support Centre."), "MG.204")],
            },
            ..Default::default()
        }),
        modules: PendingModules {
            s1: SemesterModules {
                check: ModulesCheck::Pending,
                failed: vec![FailedModule {
                    code: "EGM101".into(),
                    name: "Engineering Mathematics 1".into(),
                    component: FailedComponent::Cw,
                    cw_mark: "31".into(),
                    ..Default::default()
                }],
            },
            ..Default::default()
        },
        ..person("B00743210", "Tomasz Wojcik", "BEng Mechanical Engineering")
    });
    out.push(Student {
        advisee: Some(AdviseeRecord {
            year: Some(StudyYear::Second),
            s1: SemesterContact { contacted_on: Some(c.d(-3)), ..Default::default() },
            ..Default::default()
        }),
        modules: PendingModules { s1: SemesterModules { check: ModulesCheck::AllPassed, failed: vec![] }, ..Default::default() },
        rar: true,
        rar_notes: "Dyslexia support plan: coloured overlays, extra 25% time.".into(),
        ..person("B00732109", "Emily Clarke", "BEng Electrical Engineering")
    });

    // ---------------- Research students ----------------
    out.push(Student {
        phd: Some(PhdRecord {
            title: "Self-healing composites for wind turbine blades".into(),
            chair: "Prof. Anne Byrne".into(),
            supervisors: "Dr Alex Morgan (DoS), Dr Ruth Okafor".into(),
            fee_status: FeeStatus::Overseas,
            visa: VisaType::Student,
            visa_start: Some(c.d(-430)),
            visa_end: Some(c.d(60)), // Ends soon: on the dashboard.
            cas_number: "E4G0000000000000".into(),
            funder: Funder::DfeQr,
            start: Some(c.d(-400)),
            end: Some(c.d(-400 + 3 * 365)),
            initial: done(c.d(-280), c.d(-285)),
            confirmation: due(c.d(30)),
            annual_reports: vec![done(c.d(-40), c.d(-42)), due(c.d(325))],
            meetings: vec![online(
                weekly(meeting(c.next(-28, Weekday::Wed), at(10, 0), false, ""), 2, None, vec![]),
                Platform::Teams,
                &teams("raman"),
            )],
            ..Default::default()
        }),
        ..person("B00654321", "Priya Raman", "PhD Engineering")
    });
    out.push(Student {
        phd: Some(PhdRecord {
            title: "Acoustic metamaterials for low-frequency noise control".into(),
            chair: "Prof. Daniel Brennan".into(),
            supervisors: "Dr Alex Morgan, Prof. Daniel Brennan (DoS)".into(),
            status: ResearchStatus::WritingUp,
            funder: Funder::Vcrs,
            start: Some(c.d(-1150)),
            end: Some(c.d(-1150 + 3 * 365)),
            initial: done(c.d(-1050), c.d(-1052)),
            confirmation: done(c.d(-790), c.d(-800)),
            final_assessment: done(c.d(-250), c.d(-255)),
            annual_reports: vec![done(c.d(-770), c.d(-772)), done(c.d(-405), c.d(-410)), done(c.d(-40), c.d(-41))],
            examiners: due(c.d(20)),
            intention: due(c.d(45)),
            submission: due(c.d(120)),
            meetings: vec![room(meeting(c.d(3), at(15, 0), false, "Chapter 4 draft"), "MG.210")],
            ..Default::default()
        }),
        ..person("B00643210", "Declan Murphy", "PhD Engineering")
    });
    out.push(Student {
        phd: Some(PhdRecord {
            title: "Corrosion fatigue of offshore wind monopiles".into(),
            chair: "Prof. Anne Byrne".into(),
            status: ResearchStatus::Submitted,
            mode: StudyMode::PartTime,
            start: Some(c.d(-2200)),
            submission: done(c.d(-30), c.d(-32)),
            viva: Some(c.next(9, Weekday::Thu)),
            viva_time: at(10, 0),
            viva_location: "Board Room, MG.301".into(),
            ..Default::default()
        }),
        ..person("B00632109", "Katarzyna Lewandowska", "PhD Engineering (part time)")
    });
    out.push(Student {
        phd: Some(PhdRecord {
            degree: ResearchDegree::MSc,
            title: "Energy harvesting from footfall in public spaces".into(),
            start: Some(c.d(-70)),
            end: Some(c.d(-70 + 365)),
            annual_reports: vec![due(c.d(220))],
            custom_steps: vec![CustomStep {
                title: "Ethics approval".into(),
                milestone: due(c.d(10)),
                remind: Lead::weeks(2),
                ..Default::default()
            }],
            meetings: vec![meeting(c.d(-7), at(16, 0), true, "Literature review outline agreed.")],
            ..Default::default()
        }),
        ..person("B00621098", "Daniel Hughes", "MSc by Research")
    });
    // External PhD on a Brazilian programme.
    out.push(Student {
        phd: Some(PhdRecord {
            external: true,
            brazilian: true,
            university: "Universidade Federal de Exemplo".into(),
            title: "Reliability of power converters in photovoltaic plants".into(),
            supervisors: "Prof. Marcos Lima (UFEx), Dr Alex Morgan (co-supervisor)".into(),
            start: Some(c.d(-500)),
            brazil: BrazilRecord {
                level: BrLevel::AcademicDoctorate,
                programme: "PPG Engenharia Elétrica".into(),
                grant: Grant {
                    agency: "CAPES".into(),
                    modality: "Demanda Social".into(),
                    process: "88887.000000/2025-00".into(),
                    start: Some(c.d(-500)),
                    months: 48,
                    ..Default::default()
                },
                credits: done(c.d(-130), c.d(-140)),
                proficiency: done(c.d(-300), c.d(-320)),
                qualification: due(c.d(40)),
                defence_deadline: due(c.d(-500 + 48 * 30)),
                ..Default::default()
            },
            meetings: vec![online(
                weekly(meeting(c.next(-21, Weekday::Fri), at(13, 0), false, ""), 2, None, vec![]),
                Platform::GoogleMeet,
                "https://meet.google.com/abc-defg-hij",
            )],
            ..Default::default()
        }),
        ..person("2023100457", "Rafael Souza", "Doutorado – Engenharia Elétrica")
    });
    // External MSc (another university, no Brazilian stages).
    out.push(Student {
        phd: Some(PhdRecord {
            degree: ResearchDegree::MSc,
            external: true,
            skip_standard: true,
            university: "Technische Hochschule Beispiel".into(),
            title: "Condition monitoring of CNC spindles".into(),
            start: Some(c.d(-90)),
            custom_steps: vec![
                CustomStep { title: "Research proposal".into(), milestone: done(c.d(-30), c.d(-31)), ..Default::default() },
                CustomStep { title: "Interim presentation".into(), milestone: due(c.d(25)), remind: Lead::weeks(2), ..Default::default() },
            ],
            ..Default::default()
        }),
        ..person("TH-55120", "Jonas Weber", "MSc Mechatronics (external)")
    });

    // ---------------- Marking (not my students) ----------------
    let marking = |kind, programme: &str, sup: &str, title: &str| MarkingRecord {
        kind,
        programme: programme.into(),
        supervisor_name: sup.into(),
        supervisor_email: format!(
            "{}@{DOMAIN}",
            sup.split_whitespace().last().unwrap_or_default().to_lowercase()
        ),
        title: title.into(),
        ..Default::default()
    };
    out.push(Student {
        marking: Some(MarkingRecord {
            poster_number: "P-07".into(),
            coursework: HashMap::from([(mec528_poster, CwStatus::default())]),
            ..marking(MarkingKind::Project, "BEng", "Dr Ruth Okafor", "Smart irrigation controller")
        }),
        ..person("B00911111", "Niall Quinn", "BEng Electrical Engineering")
    });
    out.push(Student {
        marking: Some(MarkingRecord {
            poster_number: "P-11".into(),
            ..marking(MarkingKind::Project, "BEng", "Prof. Daniel Brennan", "3D-printed heat exchanger")
        }),
        ..person("B00922222", "Orla Gallagher", "BEng Mechanical Engineering")
    });
    out.push(Student {
        marking: Some(MarkingRecord {
            poster_number: "P-02".into(),
            coursework: HashMap::from([(eee840_poster, CwStatus::default())]),
            ..marking(MarkingKind::Project, "MEng", "Dr Ruth Okafor", "Autonomous greenhouse drone")
        }),
        ..person("B00933333", "Yusuf Demir", "MEng Electrical Engineering")
    });
    out.push(Student {
        marking: Some(MarkingRecord {
            report: submitted(c.d(-5)),
            ..marking(MarkingKind::Msc, "", "Dr Simon Reid", "Predictive maintenance of HVAC systems")
        }),
        ..person("B00944444", "Amara Obi", "MSc Mechanical Engineering")
    });
    out.push(Student {
        marking: Some(MarkingRecord {
            report: CwStatus { mark_1: "65".into(), mark_2: "61".into(), ..submitted(c.d(-20)) },
            ..marking(MarkingKind::Msc, "", "Dr Simon Reid", "Lightweight EV chassis design")
        }),
        ..person("B00955555", "Lucas Martin", "MSc Mechanical Engineering")
    });
    out.push(Student {
        marking: Some(MarkingRecord {
            company: "Northbridge Controls".into(),
            report: submitted(c.d(-10)),
            ..marking(MarkingKind::Placement, "", "Dr Ruth Okafor", "")
        }),
        ..person("B00966666", "Eimear Lynch", "BEng Electrical Engineering")
    });

    // One archived student from last year.
    out.push(Student {
        archived: true,
        fyp: Some(FypRecord {
            programme: "BEng".into(),
            project_title: "Wave energy converter test rig".into(),
            ..Default::default()
        }),
        notes: "Graduated with First Class Honours.".into(),
        ..person("B00800001", "Ciarán Doherty", "BEng Mechanical Engineering")
    });

    out
}

/// The modules I teach: one in marking, one with an exam to come.
fn teaching(c: &Clock) -> Vec<crate::teaching::TaughtModule> {
    use crate::teaching::{Assessment, AssessmentKind, TaughtModule};
    vec![
        TaughtModule {
            code: "EEE312".into(),
            name: "Signals and Systems".into(),
            semester: Semester::S1,
            assessments: vec![
                Assessment {
                    title: "Lab report".into(),
                    date: Some(c.d(-40)),
                    weight: Some(30),
                    scripts: Some(64),
                    marked: 41,
                    ..Default::default()
                },
                Assessment { title: "Class test".into(), date: Some(c.d(-52)), weight: Some(10), done: true, ..Default::default() },
                Assessment {
                    kind: AssessmentKind::Exam,
                    title: "Exam".into(),
                    date: Some(c.d(38)),
                    weight: Some(60),
                    scripts: Some(64),
                    ..Default::default()
                },
            ],
            notes: "Co-taught with Dr Patel, who marks questions 3 and 4 of the exam.".into(),
            ..Default::default()
        },
        TaughtModule {
            code: "EEE528".into(),
            name: "Embedded Control".into(),
            semester: Semester::S2,
            assessments: vec![
                Assessment { title: "Design project".into(), date: Some(c.d(-3)), weight: Some(50), scripts: Some(22), ..Default::default() },
                Assessment { title: "Viva".into(), date: Some(c.d(60)), weight: Some(50), mark_by: Some(c.d(67)), ..Default::default() },
            ],
            ..Default::default()
        },
    ]
}

fn entries(c: &Clock) -> Vec<CalEntry> {
    vec![
        CalEntry {
            title: "School Board".into(),
            meeting: room(meeting(c.next(2, Weekday::Wed), at(14, 0), false, ""), "MG.301"),
        },
        CalEntry {
            title: "Project allocation panel".into(),
            meeting: online(meeting(c.d(-3), at(11, 0), true, ""), Platform::Teams, "https://teams.microsoft.com/l/meetup-join/demo-panel"),
        },
    ]
}

// ---------------------------------------------------------------------------
// Spreadsheets
// ---------------------------------------------------------------------------

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn column(i: usize) -> String {
    let mut n = i + 1;
    let mut s = String::new();
    while n > 0 {
        s.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

/// A plain .xlsx: one entry per sheet, with its name and rows of text.
fn write_xlsx(path: &Path, sheets: &[(&str, Vec<Vec<String>>)]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut file = |name: &str, body: String| {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    };
    let n = sheets.len();
    let overrides: String = (1..=n)
        .map(|i| format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#))
        .collect();
    file("[Content_Types].xml", format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{overrides}</Types>"#
    ));
    file("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.into());
    let entries: String = sheets
        .iter()
        .enumerate()
        .map(|(i, (name, _))| format!(r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#, xml_escape(name), i + 1, i + 1))
        .collect();
    file("xl/workbook.xml", format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{entries}</sheets></workbook>"#
    ));
    let rels: String = (1..=n)
        .map(|i| format!(r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#))
        .collect();
    file("xl/_rels/workbook.xml.rels", format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    ));
    for (i, (_, rows)) in sheets.iter().enumerate() {
        let widths: String = (0..rows.first().map_or(0, Vec::len))
            .map(|c| {
                let w = rows.iter().filter_map(|r| r.get(c)).map(|t| t.chars().count()).max().unwrap_or(8).max(8) + 2;
                format!(r#"<col min="{0}" max="{0}" width="{w}" customWidth="1"/>"#, c + 1)
            })
            .collect();
        let mut body = String::new();
        for (r, row) in rows.iter().enumerate() {
            let _ = write!(body, r#"<row r="{}">"#, r + 1);
            for (c, text) in row.iter().enumerate() {
                if !text.is_empty() {
                    let _ = write!(body, r#"<c r="{}{}" t="inlineStr"><is><t>{}</t></is></c>"#, column(c), r + 1, xml_escape(text));
                }
            }
            body.push_str("</row>");
        }
        file(&format!("xl/worksheets/sheet{}.xml", i + 1), format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><cols>{widths}</cols><sheetData>{body}</sheetData></worksheet>"#
        ));
    }
    zip.finish().unwrap();
}

fn rows(table: &[&[&str]]) -> Vec<Vec<String>> {
    table.iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect()
}

fn spreadsheets(dir: &Path) {
    let me = MY_NAME;
    // Projects: the department's allocation list. Rows of other supervisors
    // are left out unless "Filter by" picks them; a second sheet adds the
    // poster numbers, a third the staff emails.
    write_xlsx(&dir.join("project_allocations.xlsx"), &[
        ("Allocations", rows(&[
            &["B Number", "Student Name", "Email", "Course", "Project Title", "Supervisor", "Second Marker"],
            &["B00981001", "Morgan, Ella", "morgan-e@example.ac.uk", "BEng Mechanical Engineering", "Bio-inspired gripper for soft fruit picking", me, "Dr Ruth Okafor"],
            &["B00981002", "Kowalski, Piotr", "kowalski-p@example.ac.uk", "BEng Mechanical Engineering", "Thermal management of e-bike batteries", me, "Prof. Daniel Brennan"],
            &["B00981003", "Mensah, Kwame", "mensah-k@example.ac.uk", "MEng Electrical Engineering", "Fault detection in smart grids using graph neural networks", me, "Dr Ruth Okafor"],
            &["B00981004", "Fitzgerald, Aoife", "fitzgerald-a@example.ac.uk", "BEng Biomedical Engineering", "Pressure-sensing insole for diabetic patients", me, "Dr Simon Reid"],
            &["B00981005", "Silva, Mariana", "silva-m@example.ac.uk", "MEng Mechanical Engineering", "CFD of a racing car rear wing", me, "Prof. Daniel Brennan"],
            &["B00981006", "Taylor, Josh", "taylor-j@example.ac.uk", "BEng Electrical Engineering", "Wireless charging pad efficiency", "Dr Ruth Okafor", me],
            &["B00981007", "Ng, Wing", "ng-w@example.ac.uk", "BEng Mechanical Engineering", "Recyclable composite helmet", "Prof. Daniel Brennan", me],
            &["B00981008", "Burke, Siobhan", "burke-s@example.ac.uk", "BEng Mechanical Engineering", "Gearbox noise reduction", "Dr Simon Reid", "Dr Ruth Okafor"],
            // Already in the demo file: shows as "already in Supervisor".
            &["B00912345", "Khan, Aisha", "khan-a@example.ac.uk", "BEng Mechanical Engineering", "Topology-optimised drone arm for additive manufacture", me, "Dr Ruth Okafor"],
        ])),
        ("Posters", rows(&[
            &["B Number", "Poster Number"],
            &["B00981001", "P-21"],
            &["B00981002", "P-22"],
            &["B00981003", "P-05"],
            &["B00981004", "P-23"],
            &["B00981005", "P-06"],
            &["B00981006", "P-24"],
            &["B00981007", "P-25"],
            &["B00981008", "P-26"],
        ])),
        ("Staff", rows(&[
            &["Name", "Email"],
            &[me, MY_EMAIL],
            &["Dr Ruth Okafor", "r.okafor@example.ac.uk"],
            &["Prof. Daniel Brennan", "d.brennan@example.ac.uk"],
            &["Dr Simon Reid", "s.reid@example.ac.uk"],
        ])),
    ]);

    // Placement: the list of visits, by academic visitor.
    write_xlsx(&dir.join("placement_visits.xlsx"), &[("Visits", rows(&[
        &["B Number", "First Name", "Last Name", "Email", "Course", "Placement Company", "Work Email", "Academic Visitor", "Line Manager", "Line Manager Email"],
        &["B00872001", "Rory", "Campbell", "campbell-r@example.ac.uk", "BEng Mechanical Engineering", "Foyle Precision Engineering", "r.campbell@foyle.example.com", me, "Linda Moore", "linda.moore@foyle.example.com"],
        &["B00872002", "Zara", "Hussain", "hussain-z@example.ac.uk", "BEng Electrical Engineering", "Bann Valley Power", "z.hussain@bannvalley.example.com", me, "Kevin Doyle", "kevin.doyle@bannvalley.example.com"],
        &["B00872003", "Liam", "McAllister", "mcallister-l@example.ac.uk", "MEng Mechanical Engineering", "Sperrin Automotive", "liam.m@sperrin.example.com", me, "Grainne Kelly", "g.kelly@sperrin.example.com"],
        &["B00872004", "Chloe", "Russell", "russell-c@example.ac.uk", "BEng Biomedical Engineering", "Antrim Health Tech", "c.russell@antrimhealth.example.com", "Dr Ruth Okafor", "Peter Hall", "p.hall@antrimhealth.example.com"],
    ]))]);

    // Advisees: a mentor list with first and last names in separate columns.
    write_xlsx(&dir.join("advisees.xlsx"), &[("Advisees", rows(&[
        &["Student Number", "Forename", "Surname", "Email", "Programme", "Mentor"],
        &["B00771001", "Megan", "Stewart", "stewart-m@example.ac.uk", "BEng Mechanical Engineering", me],
        &["B00771002", "Ahmed", "Farouk", "farouk-a@example.ac.uk", "BEng Electrical Engineering", me],
        &["B00771003", "Isla", "Reid", "reid-i@example.ac.uk", "BEng Mechanical Engineering", me],
        &["B00771004", "Callum", "Boyd", "boyd-c@example.ac.uk", "BEng Biomedical Engineering", me],
        &["B00771005", "Sofia", "Rossi", "rossi-s@example.ac.uk", "BEng Mechanical Engineering", "Prof. Daniel Brennan"],
    ]))]);

    // Marking › Final-year projects: the poster list, mine by second marker.
    write_xlsx(&dir.join("poster_list_second_marking.xlsx"), &[("Poster session", rows(&[
        &["Poster No", "B Number", "Student Name", "Course", "Project Title", "Supervisor", "Supervisor Email", "Second Marker", "Second Marker Email"],
        &["P-31", "B00991001", "Adam Fleming", "BEng Mechanical Engineering", "Tidal turbine blade fatigue", "Dr Ruth Okafor", "r.okafor@example.ac.uk", me, MY_EMAIL],
        &["P-32", "B00991002", "Nadia Rahman", "BEng Electrical Engineering", "Smart home energy dashboard", "Prof. Daniel Brennan", "d.brennan@example.ac.uk", me, MY_EMAIL],
        &["P-33", "B00991003", "Eoin Walsh", "MEng Mechanical Engineering", "Morphing wing actuator", "Dr Simon Reid", "s.reid@example.ac.uk", me, MY_EMAIL],
        &["P-34", "B00991004", "Holly Carson", "BEng Biomedical Engineering", "Low-cost ECG patch", "Dr Ruth Okafor", "r.okafor@example.ac.uk", me, MY_EMAIL],
        &["P-35", "B00991005", "Victor Popescu", "BEng Mechanical Engineering", "Bicycle regenerative braking", "Dr Simon Reid", "s.reid@example.ac.uk", "Dr Ruth Okafor", "r.okafor@example.ac.uk"],
    ]))]);

    // Marking › MSc dissertations.
    write_xlsx(&dir.join("msc_dissertations.xlsx"), &[("MSc", rows(&[
        &["B Number", "Name", "Email", "Dissertation Title", "Supervisor", "2nd Marker"],
        &["B00961001", "Fatima Zahra", "zahra-f@example.ac.uk", "Digital twins for water treatment plants", "Dr Simon Reid", me],
        &["B00961002", "George Mitchell", "mitchell-g@example.ac.uk", "Additive repair of turbine blades", "Prof. Daniel Brennan", me],
        &["B00961003", "Mei Lin", "lin-m@example.ac.uk", "Battery state-of-health estimation", "Dr Ruth Okafor", "Dr Simon Reid"],
    ]))]);
}

// ---------------------------------------------------------------------------
// Calendar files
// ---------------------------------------------------------------------------

fn ics_date(d: NaiveDate) -> String {
    d.format("%Y%m%d").to_string()
}

/// Lines joined with CRLF, as RFC 5545 asks.
fn write_ics(path: &Path, events: &[String]) {
    let mut text = String::from(
        "BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//Demo//Calendar export//EN\nCALSCALE:GREGORIAN\nMETHOD:PUBLISH\n",
    );
    for e in events {
        text.push_str(e);
    }
    text.push_str("END:VCALENDAR\n");
    std::fs::write(path, text.replace('\n', "\r\n")).unwrap();
}

fn vevent(uid: &str, start: NaiveDate, from: &str, to: &str, tz: &str, summary: &str, extra: &[String]) -> String {
    let mut e = format!(
        "BEGIN:VEVENT\nUID:{uid}\nDTSTAMP:20260101T090000Z\nDTSTART;TZID={tz}:{d}T{from}\nDTEND;TZID={tz}:{d}T{to}\nSUMMARY:{summary}\n",
        d = ics_date(start)
    );
    for line in extra {
        e.push_str(line);
        e.push('\n');
    }
    e.push_str("END:VEVENT\n");
    e
}

fn attendee(name: &str, email: &str) -> String {
    format!("ATTENDEE;CN=\"{name}\";ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION:mailto:{email}")
}

fn calendars(dir: &Path, c: &Clock) {
    // Outlook: a weekly project meeting with a new student (from the
    // allocations spreadsheet), a week cancelled and a week moved; an advisee
    // meeting with a student already in the file.
    let first = c.next(1, Weekday::Tue);
    let skipped = first + Days::new(14);
    let moved_from = first + Days::new(21);
    let moved_to = moved_from + Days::new(1);
    let tz = "GMT Standard Time";
    let organiser = format!("ORGANIZER;CN=\"{MY_NAME}\":mailto:{MY_EMAIL}");
    let teams_desc = "DESCRIPTION:Microsoft Teams meeting\\nJoin: https://teams.microsoft.com/l/meetup-join/demo-weekly-project";
    write_ics(&dir.join("outlook_meetings.ics"), &[
        vevent("demo-outlook-weekly-project@example.ac.uk", first, "150000", "153000", tz, "Project meeting – Ella Morgan", &[
            organiser.clone(),
            attendee("Ella Morgan", "morgan-e@example.ac.uk"),
            "LOCATION:Microsoft Teams Meeting".into(),
            teams_desc.into(),
            "RRULE:FREQ=WEEKLY;COUNT=8".to_string(),
            format!("EXDATE;TZID={tz}:{}T150000", ics_date(skipped)),
        ]),
        vevent("demo-outlook-weekly-project@example.ac.uk", moved_to, "160000", "163000", tz, "Project meeting – Ella Morgan (moved)", &[
            format!("RECURRENCE-ID;TZID={tz}:{}T150000", ics_date(moved_from)),
            organiser.clone(),
            attendee("Ella Morgan", "morgan-e@example.ac.uk"),
            "LOCATION:Microsoft Teams Meeting".into(),
            teams_desc.into(),
        ]),
        vevent("demo-outlook-advisee@example.ac.uk", c.d(3), "120000", "123000", tz, "Advisee catch-up", &[
            organiser.clone(),
            attendee("Sean O'Neill", "oneill-s@example.ac.uk"),
            "LOCATION:MG.204".into(),
        ]),
        vevent("demo-outlook-board@example.ac.uk", c.next(8, Weekday::Mon), "100000", "113000", tz, "Teaching committee", &[
            organiser,
            attendee("Dr Ruth Okafor", "r.okafor@example.ac.uk"),
            "LOCATION:MG.301".into(),
        ]),
    ]);

    // Google Calendar: research meetings, an external student in Brazil (in
    // their own time zone, moved to local time on import), a cancelled
    // event, and a staff event that stays in the calendar on its own.
    let tz = "Europe/London";
    write_ics(&dir.join("google_calendar.ics"), &[
        vevent("demo-google-phd-progress@google.com", c.d(4), "110000", "120000", tz, "PhD progress review – Priya", &[
            attendee("Priya Raman", "raman-p@example.ac.uk"),
            attendee("Dr Ruth Okafor", "r.okafor@example.ac.uk"),
            "LOCATION:https://meet.google.com/xyz-abcd-efg".into(),
            "DESCRIPTION:Review of confirmation report draft.".into(),
        ]),
        vevent("demo-google-brazil@google.com", c.next(5, Weekday::Thu), "100000", "110000", "America/Sao_Paulo", "Orientação – Rafael Souza", &[
            attendee("Rafael Souza", "souza-r@example.ac.uk"),
            "LOCATION:https://zoom.us/j/0000000002".into(),
        ]),
        vevent("demo-google-msc@google.com", c.next(7, Weekday::Mon), "140000", "150000", tz, "MSc supervision – Daniel Hughes", &[
            attendee("Daniel Hughes", "hughes-d@example.ac.uk"),
            "LOCATION:MG.210".into(),
            "RRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=5".into(),
        ]),
        vevent("demo-google-cancelled@google.com", c.d(2), "090000", "100000", tz, "Lab induction (cancelled)", &[
            "STATUS:CANCELLED".into(),
            "LOCATION:Engineering Workshop".into(),
        ]),
        vevent("demo-google-openday@google.com", c.next(10, Weekday::Sat), "100000", "140000", tz, "Open Day – Engineering stand", &[
            "LOCATION:Main Foyer".into(),
        ]),
    ]);
}

#[test]
#[ignore = "writes the demo files; run by hand"]
fn generate() {
    let day = std::env::var("DEMO_DATE")
        .ok()
        .map(|d| NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").expect("DEMO_DATE as YYYY-MM-DD"))
        .unwrap_or_else(crate::ui::widgets::today);
    let dir = std::env::var_os("DEMO_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("demo"));
    let imports = dir.join("imports");
    std::fs::create_dir_all(&imports).unwrap();
    // Offsets are counted from the Monday of the demo week, so meetings keep
    // to weekdays whichever day this runs for.
    let c = Clock(day - Days::new(u64::from(day.weekday().num_days_from_monday())));

    let settings = settings(&c);
    let db = Database {
        students: students(&c, &settings),
        entries: entries(&c),
        teaching: teaching(&c),
        settings,
        ..Default::default()
    };
    let path = dir.join("demo.svt");
    for old in [path.clone(), path.with_extension("svt.bak"), path.with_extension("bak")] {
        let _ = std::fs::remove_file(old);
    }
    drop(Vault::create(&path, PASSWORD, &db).unwrap());
    let back = crate::storage::read_database(&path, PASSWORD, None).unwrap();
    assert_eq!(back.students.len(), db.students.len());

    spreadsheets(&imports);
    calendars(&imports, &c);

    // The importers read what was written.
    for name in ["project_allocations", "placement_visits", "advisees", "poster_list_second_marking", "msc_dissertations"] {
        let sheets = crate::sheet_import::read_workbook(&imports.join(format!("{name}.xlsx"))).unwrap();
        let sheet = crate::sheet_import::import(&sheets).unwrap();
        assert!(!sheet.students.is_empty(), "{name}");
        println!("{name}.xlsx: {} rows", sheet.students.len());
    }

    let local = jiff::tz::TimeZone::get("Europe/London").unwrap();
    for name in ["outlook_meetings", "google_calendar"] {
        let text = std::fs::read_to_string(imports.join(format!("{name}.ics"))).unwrap();
        let events = crate::ics_import::parse(&text, &local);
        assert!(!events.is_empty(), "{name}");
        for e in &events {
            let m = &e.meeting;
            println!("  {name}.ics: {} | {:?} {:?} | online {} {:?} | repeat {:?} | guests {:?}", e.title, m.date, m.time, m.online, m.platform, m.repeat.as_ref().map(|r| (r.every_weeks, r.until, r.exceptions.len())), e.guests);
        }
    }

    println!("\nDashboard on {day}:");
    for a in back.attention(day) {
        let who = back.students.iter().find(|s| s.id == a.student_id).map_or("?", |s| s.name.as_str());
        println!("  [{:?}] {who}: {}", a.severity, a.message);
    }
    let events = back.events();
    println!("\nUpcoming:");
    for e in upcoming(&events, day, 21) {
        println!("  {} {:?} {}", e.date, e.time, e.title);
    }

    println!("Demo day {day}: {} students in {}", db.students.len(), path.display());
    println!("Password: {PASSWORD}");
}

//! Detail panel: common details plus a collapsible section per role.

use egui::{Align, Layout, RichText, Ui};

use crate::model::{
    AdviseeRecord, CustomStep, FypRecord, MarkingRecord, PhdRecord, PlacementRecord, Settings, Student, StudyYear, is_cpf, is_ni_number,
    masked,
};
use crate::ui::widgets::Share;
use crate::ui::{advisee, fyp, icons, marking, modules, phd, placement, theme, widgets};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Fyp,
    Phd,
    Placement,
    Advisee,
    Marking,
}

impl Role {
    /// Icon and colour of its chip and section.
    fn style(self) -> (&'static str, egui::Color32) {
        match self {
            Role::Fyp => (icons::BOOK_OPEN_TEXT, theme::accent()),
            Role::Phd => (icons::GRADUATION_CAP, theme::PLUM),
            Role::Placement => (icons::BUILDINGS, theme::AMBER),
            Role::Advisee => (icons::CHAT_CIRCLE_TEXT, theme::GREEN),
            Role::Marking => (icons::EXAM, theme::GREY),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Fyp => "Project supervision",
            Role::Phd => "Research supervision",
            Role::Placement => "Placement",
            Role::Advisee => "Studies Advisee",
            Role::Marking => "Marking",
        }
    }
}

pub enum FormAction {
    None,
    Close,
    Delete,
    RemoveRole(Role),
    /// Send the meeting or visit: an invite file or Google Calendar.
    Share(Share),
    /// Show the hidden registration number of this student.
    Reveal,
    /// Hide it again.
    Hide,
    /// Open the student's timetable.
    Timetable,
    /// Open the student's RAR notes, which asks for the password.
    RarNotes,
}

/// What of a student's private details is on screen; the eye buttons
/// switch `details` and `marks`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown {
    /// Name, number and email; off in privacy mode, or once hidden.
    pub details: bool,
    /// Coursework marks.
    pub marks: bool,
    /// The registration number of an external student, hidden by Settings › Privacy.
    pub number: bool,
}

/// Dots for a hidden value, a dash for an empty one.
pub fn hidden_value(ui: &mut Ui, text: &str) {
    if text.trim().is_empty() {
        ui.label(RichText::new("–").color(theme::muted(ui)));
    } else {
        ui.label(RichText::new("•".repeat(8)).monospace().color(theme::muted(ui)));
    }
}

pub fn show(ui: &mut Ui, s: &mut Student, settings: &Settings, duplicate_b: bool, shown: &mut Shown) -> FormAction {
    let mut action = FormAction::None;
    let private = !shown.details;
    let hidden = private || (s.number_hidden(settings) && !shown.number);
    ui.horizontal(|ui| {
        theme::avatar(ui, if private { "" } else { &s.name }, 52.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let name = if private {
                "•".repeat(10)
            } else if s.name.is_empty() {
                "New student".into()
            } else {
                s.name.clone()
            };
            ui.label(theme::serif(name, 24.0));
            let mut sub = vec![];
            let number = if hidden { masked(&s.b_number) } else { s.b_number.clone() };
            if !number.is_empty() {
                sub.push(number.as_str());
            }
            if !s.course.is_empty() {
                sub.push(s.course.as_str());
            }
            if !sub.is_empty() {
                ui.label(RichText::new(sub.join(" · ")).color(theme::muted(ui)));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui
                .add(egui::Button::new(RichText::new(icons::X).size(15.0)).frame(false))
                .on_hover_text("Close")
                .clicked()
            {
                action = FormAction::Close;
            }
            let filled = !s.timetable.is_empty();
            let color = if filled { theme::fg(ui, theme::accent()) } else { theme::muted(ui) };
            let timetable = ui.add(egui::Button::new(RichText::new(icons::CALENDAR_DOTS).size(17.0).color(color)).frame(false));
            // Named by what it does, for screen readers and tests.
            timetable.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Timetable"));
            let hover = if filled { "Timetable: when this student is busy" } else { "Add the times this student is busy" };
            if timetable.on_hover_text(hover).clicked() {
                action = FormAction::Timetable;
            }
        });
    });
    // Clicking a role's chip opens its section and scrolls to it.
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        ui.add_space(60.0);
        let mut role_chip = |ui: &mut Ui, role: Role, text: String| {
            let (icon, color) = role.style();
            if theme::chip_button(ui, format!("{icon} {text}"), color)
                .on_hover_text(format!("Go to {}", role.label()))
                .clicked()
            {
                jump = Some(role);
            }
        };
        if let Some(f) = &s.fyp {
            role_chip(ui, Role::Fyp, settings.programme_short(&f.programme));
        }
        if let Some(p) = &s.phd {
            let ext = match (p.external, p.brazilian_programme(), p.brazil.programme.trim()) {
                (true, true, programme) if !programme.is_empty() => format!(" External · {programme}"),
                (true, _, _) => " External".to_string(),
                (false, _, _) => String::new(),
            };
            role_chip(ui, Role::Phd, format!("{}{ext}", p.degree_label()));
        }
        if s.placement.is_some() {
            role_chip(ui, Role::Placement, "Placement".into());
        }
        if s.advisee.is_some() {
            role_chip(ui, Role::Advisee, "Advisee".into());
        }
        if let Some(m) = &s.marking {
            let what = match m.kind {
                crate::model::MarkingKind::Project => format!("2nd marker · {}", settings.programme_short(&m.programme)),
                crate::model::MarkingKind::Msc => "2nd marker · MSc".into(),
                crate::model::MarkingKind::Placement => "Marking · Placement report".into(),
            };
            role_chip(ui, Role::Marking, what);
        }
        if s.archived {
            theme::chip(ui, format!("{} archived", icons::ARCHIVE), theme::GREY);
        }
    });
    ui.add_space(10.0);

    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        {
            let eye = |ui: &mut Ui| {
                if theme::eye_button(ui, shown.details, "the student's details") {
                    shown.details = !shown.details;
                }
            };
            let details = (icons::STUDENT, "Details", theme::ink(ui));
            theme::fold_card(ui, "details", details, true, false, eye, |ui| {
                widgets::form_grid(ui, "details-grid", |ui| {
                    let external = s.external();
                    ui.label(crate::model::id_label(external));
                    ui.vertical(|ui| {
                        let (hint, number) = if external {
                            ("Registration number at their university", "registration number")
                        } else {
                            ("B00123456", "B number")
                        };
                        if private {
                            hidden_value(ui, &s.b_number);
                        } else if hidden {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(masked(&s.b_number)).monospace());
                                let hover = if settings.reveal_needs_password {
                                    "Show the registration number (asks for your password)"
                                } else {
                                    "Show the registration number"
                                };
                                if ui.button(format!("{} Reveal", icons::EYE)).on_hover_text(hover).clicked() {
                                    action = FormAction::Reveal;
                                }
                            });
                        } else if s.number_hidden(settings) {
                            ui.horizontal(|ui| {
                                let width = (ui.available_width() - 90.0).max(120.0);
                                ui.add(egui::TextEdit::singleline(&mut s.b_number).hint_text(hint).desired_width(width));
                                if ui.button(format!("{} Hide", icons::EYE_SLASH)).clicked() {
                                    action = FormAction::Hide;
                                }
                            });
                        } else {
                            widgets::text_field(ui, &mut s.b_number, hint);
                        }
                        let id = if is_cpf(&s.b_number) {
                            Some("This is a CPF")
                        } else if is_ni_number(&s.b_number) {
                            Some("This looks like a National Insurance number")
                        } else {
                            None
                        };
                        if let Some(id) = id.filter(|_| external && !private) {
                            ui.label(
                                RichText::new(format!("{} {id} – avoid sharing it", icons::KEY))
                                    .small()
                                    .color(theme::muted(ui)),
                            );
                        }
                        if duplicate_b {
                            ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} Another student has this {number}", icons::WARNING));
                        }
                    });
                    ui.end_row();
                    ui.label("Name");
                    if private {
                        hidden_value(ui, &s.name);
                    } else {
                        widgets::text_field(ui, &mut s.name, "Full name");
                    }
                    ui.end_row();
                    ui.label("Email");
                    if private {
                        hidden_value(ui, &s.email);
                    } else {
                        widgets::text_field(ui, &mut s.email, "University email");
                    }
                    ui.end_row();
                    ui.label("Course");
                    widgets::text_field(ui, &mut s.course, "e.g. BEng Mechanical Engineering");
                    ui.end_row();
                    let local = s.local(settings);
                    if let Some(a) = s.advisee.as_mut().filter(|_| local) {
                        ui.label("Year");
                        let mut options = vec![(None, "Not set")];
                        options.extend(StudyYear::ALL.map(|y| (Some(y), y.label())));
                        theme::segmented(ui, &mut a.year, &options);
                        ui.end_row();
                    }
                    if local {
                        ui.label("RAR");
                        if private {
                            // Dots whatever its value: even that it is ticked is private.
                            hidden_value(ui, "hidden");
                        } else {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut s.rar, "");
                                if s.rar && ui.button("RAR Notes").clicked() {
                                    action = FormAction::RarNotes;
                                }
                            });
                        }
                        ui.end_row();
                    }
                    ui.label("Archived");
                    ui.checkbox(&mut s.archived, "Hide from lists and dashboard");
                    ui.end_row();
                });
                widgets::notes(ui, &mut s.notes, "General notes…");
            });
        }

        ui.add_space(10.0);
        reminders(ui, &mut s.reminders);

        if s.follows_modules(settings) {
            ui.add_space(10.0);
            modules::card(ui, s, settings, shown);
        }

        // At most one invite button is clicked per frame.
        let mut invite = None;
        let id = s.id;
        let timetable = &s.timetable;
        if let Some(f) = &mut s.fyp {
            role_section(ui, Role::Fyp, jump, &mut action, |ui| {
                if let Some(share) = fyp::show(ui, f, settings, timetable, shown) {
                    invite = Some(share);
                }
            });
        }
        if let Some(p) = &mut s.phd {
            role_section(ui, Role::Phd, jump, &mut action, |ui| {
                if let Some(share) = phd::show(ui, p, settings, timetable, id) {
                    invite = Some(share);
                }
            });
        }
        if let Some(p) = &mut s.placement {
            role_section(ui, Role::Placement, jump, &mut action, |ui| {
                if let Some(share) = placement::show(ui, p, settings, timetable, id, shown) {
                    invite = Some(share);
                }
            });
        }
        if let Some(a) = &mut s.advisee {
            role_section(ui, Role::Advisee, jump, &mut action, |ui| {
                if let Some(share) = advisee::show(ui, a, settings, timetable) {
                    invite = Some(share);
                }
            });
        }
        if let Some(m) = &mut s.marking {
            role_section(ui, Role::Marking, jump, &mut action, |ui| marking::show(ui, m, settings, shown));
        }
        if let Some(share) = invite {
            action = FormAction::Share(share);
        }

        if s.fyp.is_none() || s.phd.is_none() || s.placement.is_none() || s.advisee.is_none() || s.marking.is_none() {
            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Add role").color(theme::muted(ui)));
                if s.fyp.is_none() && ui.button(format!("{} Project supervision", icons::PLUS)).clicked() {
                    s.fyp = Some(FypRecord::default());
                }
                if s.phd.is_none() && ui.button(format!("{} Research (PhD / MSc)", icons::PLUS)).clicked() {
                    s.phd = Some(PhdRecord::default());
                }
                if s.placement.is_none() && ui.button(format!("{} Placement", icons::PLUS)).clicked() {
                    s.placement = Some(PlacementRecord::default());
                }
                if s.advisee.is_none() && ui.button(format!("{} Studies Advisee", icons::PLUS)).clicked() {
                    s.advisee = Some(AdviseeRecord::default());
                }
                if s.marking.is_none()
                    && ui
                        .button(format!("{} Marking", icons::PLUS))
                        .on_hover_text("I mark their work (second marker, or a placement report) but don't supervise them")
                        .clicked()
                {
                    s.marking = Some(MarkingRecord::default());
                }
            });
        }

        ui.add_space(16.0);
        if theme::remove_button(ui, format!("{} Delete student…", icons::TRASH)).clicked() {
            action = FormAction::Delete;
        }
        ui.add_space(8.0);
    });
    action
}

/// `jump`: the role whose chip was clicked, to open and scroll to.
/// The student's own reminders, under their details so that they are in
/// sight on opening the student: anything, on a date, shown under Needs
/// attention a number of days before it. Laid out as a to-do list, as the
/// text is what matters: ticked when done, the text across the card, and
/// the date and how long before it underneath. With none, the card is its
/// heading and button.
fn reminders(ui: &mut Ui, items: &mut Vec<CustomStep>) {
    let mut add = false;
    let right = |ui: &mut Ui| {
        let resp = ui.small_button(format!("{} Add reminder", icons::PLUS));
        if resp.on_hover_text("Something to remember about this student, shown under Needs attention before its date").clicked() {
            add = true;
        }
    };
    let today = widgets::today();
    let mut remove = None;
    let title = (icons::BELL, "Reminders", theme::ink(ui));
    theme::fold_card(ui, "reminders", title, true, false, right, |ui| {
        for (i, r) in items.iter_mut().enumerate() {
            if i > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            ui.push_id(r.id, |ui| {
                if reminder_row(ui, r, today) {
                    remove = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        items.remove(i);
    }
    if add {
        items.push(CustomStep::reminder());
    }
}

/// One reminder; true if it is to be removed.
fn reminder_row(ui: &mut Ui, r: &mut CustomStep, today: chrono::NaiveDate) -> bool {
    let mut remove = false;
    let m = &r.milestone;
    let color = match m.deadline {
        _ if m.done => theme::muted(ui),
        Some(due) if due < today => theme::fg(ui, theme::RED),
        Some(_) if r.shows_from().is_some_and(|from| from <= today) => theme::fg(ui, theme::AMBER),
        _ => ui.visuals().text_color(),
    };
    ui.spacing_mut().item_spacing.y = 2.0;
    let start = ui.cursor().left();
    let mut text_left = start;
    ui.horizontal(|ui| {
        let done = ui.checkbox(&mut r.milestone.done, "").on_hover_text("Done: no longer shown under Needs attention");
        if done.changed() {
            r.milestone.done_on = r.milestone.done.then_some(today);
        }
        // The bin at the end, the text filling what is left: the row fits
        // the card rather than widening the panel.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked = theme::trash_button(ui).on_hover_text("Remove this reminder").clicked();
            let ask = |_: &()| {
                let blank = *r == CustomStep { id: r.id, ..CustomStep::reminder() };
                (!blank).then(|| widgets::Ask {
                    title: "Remove this reminder?".into(),
                    body: match r.title.trim() {
                        "" => "The reminder is removed, with its date.".into(),
                        title => format!("“{title}” is removed, with its date."),
                    },
                    button: "Remove".into(),
                })
            };
            if widgets::confirmed(ui, egui::Id::unique(("remove-reminder", r.id)), clicked.then_some(()), ask).is_some() {
                remove = true;
            }
            let size = [ui.available_width(), ui.spacing().interact_size.y + 4.0];
            let text = ui.add_sized(
                size,
                egui::TextEdit::singleline(&mut r.title)
                    .hint_text("What to remember, e.g. ask about the ethics form")
                    .text_color(color),
            );
            text_left = text.rect.left();
        });
    });
    // Under the text, past the tick.
    let indent = text_left - start;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        widgets::opt_date(ui, "date", &mut r.milestone.deadline);
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(RichText::new("Remind me").small().color(theme::muted(ui)));
        // Days only: a number of days is all it asks for.
        r.remind.unit = crate::model::LeadUnit::Days;
        ui.add(egui::DragValue::new(&mut r.remind.amount).range(0..=365))
            .on_hover_text("Days before the date it goes under Needs attention; 0 is the day itself");
        let days = if r.remind.amount == 1 { "day before" } else { "days before" };
        ui.label(RichText::new(days).small().color(theme::muted(ui)));
    });
    let note = match (r.milestone.done, r.milestone.deadline, r.shows_from()) {
        (true, _, _) => r.milestone.done_on.map(|d| format!("{} Done {}", icons::CHECK, d.format("%d %b %Y"))),
        (false, None, _) => Some("Choose a date for it to show under Needs attention".into()),
        (false, Some(due), _) if due < today => Some(format!("{} Overdue: under Needs attention until ticked", icons::BELL)),
        (false, Some(_), Some(from)) if from <= today => Some(format!("{} Under Needs attention now", icons::BELL)),
        (false, Some(_), Some(from)) => {
            let later = if r.milestone.remind_from.is_some() { " (put off)" } else { "" };
            Some(format!("{} Under Needs attention from {}{later}", icons::BELL, from.format("%a %d %b %Y")))
        }
        _ => None,
    };
    ui.horizontal(|ui| {
        ui.add_space(indent);
        if let Some(note) = note {
            ui.label(RichText::new(note).small().color(theme::muted(ui)));
        }
        if !r.milestone.done && r.milestone.remind_from.is_some() {
            let resp = ui.small_button(icons::BELL);
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Usual reminder"));
            if resp.on_hover_text("Put off from the dashboard. Click to be reminded at the usual time again.").clicked() {
                r.milestone.remind_from = None;
            }
        }
    });
    remove
}

fn role_section(ui: &mut Ui, role: Role, jump: Option<Role>, action: &mut FormAction, add: impl FnOnce(&mut Ui)) {
    let (icon, color) = role.style();
    ui.add_space(10.0);
    let (card, _) = theme::fold_card(ui, role.label(), (icon, role.label(), color), true, jump == Some(role), |_| {}, |ui| {
        add(ui);
        ui.add_space(8.0);
        if theme::remove_button(ui, format!("Remove {} record…", role.label())).clicked() {
            *action = FormAction::RemoveRole(role);
        }
    });
    if jump == Some(role) {
        ui.scroll_to_rect(card.rect, Some(Align::TOP));
    }
}

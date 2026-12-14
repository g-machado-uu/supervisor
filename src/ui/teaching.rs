//! My Teaching: the modules I teach, each in a card of its own with its
//! coursework and exams, and above them the marking due across them all.

use chrono::NaiveDate;
use egui::{RichText, Sense, Ui};
use uuid::Uuid;

use crate::model::{MARKING_WORKING_DAYS, Semester, Settings};
use crate::teaching::{Assessment, AssessmentKind, DueItem, MarkingState, TaughtModule, still_to_mark};
use crate::ui::{dashboard, icons, theme, widgets};

/// Temporary-data key: the module card to scroll to.
const GOTO: &str = "teaching-goto";

/// Whether a module's card is open for editing.
fn editing_id(module: Uuid) -> egui::Id {
    egui::Id::unique(("teaching-editing", module))
}

/// What a module card asks of the page.
enum CardAction {
    None,
    /// Remove the module, once confirmed if anything is recorded in it.
    Remove,
    /// Remove one of its assessments, likewise.
    RemoveAssessment(Uuid),
}

pub fn show(ui: &mut Ui, settings: &Settings, modules: &mut Vec<TaughtModule>) {
    let today = widgets::today();
    let mut add = false;
    theme::page_header(
        ui,
        "My Teaching",
        "The modules you teach, their coursework and exams, and when your marks and feedback are due",
        |ui| {
            if ui.add(theme::primary_button(format!("{}  Add module", icons::PLUS))).clicked() {
                add = true;
            }
        },
    );
    let goto_id = egui::Id::unique(GOTO);
    let mut goto = ui.data_mut(|d| d.remove_temp::<Uuid>(goto_id));

    let mut remove_module: Option<Uuid> = None;
    let mut remove_assessment: Option<(Uuid, Uuid)> = None;
    egui::ScrollArea::vertical().id_salt("teaching-page").auto_shrink(false).show(ui, |ui| {
        // Clear of the scroll bar, and not so wide that a row is hard to follow.
        ui.set_max_width((ui.available_width() - 12.0).min(1080.0));
        ui.spacing_mut().item_spacing.y = 14.0;
        if modules.is_empty() {
            if empty_state(ui) {
                add = true;
            }
        } else if let Some(module) = due_card(ui, settings, modules, today) {
            ui.data_mut(|d| d.insert_temp(goto_id, module));
        }
        if add {
            let module = TaughtModule::default();
            ui.data_mut(|d| d.insert_temp(editing_id(module.id), true));
            goto = Some(module.id);
            modules.push(module);
        }
        for module in modules.iter_mut() {
            let (rect, action) = module_card(ui, settings, module, today);
            if goto == Some(module.id) {
                ui.scroll_to_rect(rect.expand(8.0), Some(egui::Align::TOP));
            }
            match action {
                CardAction::None => {}
                CardAction::Remove => remove_module = Some(module.id),
                CardAction::RemoveAssessment(a) => remove_assessment = Some((module.id, a)),
            }
        }
        ui.add_space(12.0);
    });

    // Removing asks first when something would be lost.
    let ask_module = |id: &Uuid| {
        let m = modules.iter().find(|m| m.id == *id)?;
        let n = m.assessments.len();
        (n > 0 || !m.notes.trim().is_empty()).then(|| widgets::Ask {
            title: "Remove this module?".into(),
            body: match n {
                0 => format!("{} is removed from My Teaching, with its notes.", m.title()),
                1 => format!("{} is removed from My Teaching, with its coursework or exam and what is recorded of its marking.", m.title()),
                n => format!("{} is removed from My Teaching, with its {n} courseworks and exams and what is recorded of their marking.", m.title()),
            },
            button: "Remove".into(),
        })
    };
    if let Some(id) = widgets::confirmed(ui, egui::Id::unique("teaching-remove-module"), remove_module, ask_module) {
        modules.retain(|m| m.id != id);
    }
    let ask_assessment = |(module, id): &(Uuid, Uuid)| {
        let a = modules.iter().find(|m| m.id == *module)?.assessments.iter().find(|a| a.id == *id)?;
        a.has_records().then(|| widgets::Ask {
            title: format!("Remove {}?", a.name()),
            body: "Its dates and the marking recorded for it are removed.".into(),
            button: "Remove".into(),
        })
    };
    if let Some((module, id)) =
        widgets::confirmed(ui, egui::Id::unique("teaching-remove-assessment"), remove_assessment, ask_assessment)
        && let Some(m) = modules.iter_mut().find(|m| m.id == module)
    {
        m.assessments.retain(|a| a.id != id);
    }
}

/// Before any module is added: what this page is for. Returns whether
/// "Add module" was clicked.
fn empty_state(ui: &mut Ui) -> bool {
    theme::card(ui, "", |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(18.0);
            theme::icon_badge(ui, icons::CHALKBOARD_TEACHER, theme::BRASS, 56.0);
            ui.add_space(6.0);
            ui.label(theme::serif("No modules yet", 22.0));
            ui.add_space(2.0);
            let width = ui.available_width().min(540.0);
            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Add the modules you teach, with the deadlines of their coursework and the dates of their exams. \
                             Supervisor works out when your marks and feedback are due ({MARKING_WORKING_DAYS} working days on, \
                             leaving out weekends and the vacations in Settings), and reminds you on the dashboard."
                        ))
                        .color(theme::muted(ui)),
                    )
                    .wrap(),
                );
            });
            ui.add_space(10.0);
            let clicked = ui.add(theme::primary_button(format!("{}  Add module", icons::PLUS))).clicked();
            ui.add_space(18.0);
            clicked
        })
        .inner
    })
}

/// The colour and words for where an assessment's marking is.
fn state_style(state: MarkingState, settings: &Settings) -> (egui::Color32, String) {
    let days = |n: i64| if n == 1 { "1 working day".to_string() } else { format!("{n} working days") };
    match state {
        MarkingState::Done => (theme::GREEN, "returned".into()),
        MarkingState::NoDate => (theme::GREY, "no date yet".into()),
        MarkingState::Upcoming { on, .. } => (theme::GREY, format!("marking from {}", on.format("%a %d %b"))),
        MarkingState::Marking { left: 0, .. } => (theme::RED, "due today".into()),
        MarkingState::Marking { left, .. } if left <= i64::from(settings.marking_reminder_days).max(3) => {
            (theme::AMBER, format!("{} left", days(left)))
        }
        MarkingState::Marking { left, .. } => (theme::accent(), format!("{} left", days(left))),
        MarkingState::Overdue { late: 0, .. } => (theme::RED, "overdue".into()),
        MarkingState::Overdue { late, .. } => (theme::RED, format!("overdue by {}", days(late))),
    }
}

fn kind_icon(kind: AssessmentKind) -> &'static str {
    match kind {
        AssessmentKind::Coursework => icons::NOTE_PENCIL,
        AssessmentKind::Exam => icons::EXAM,
    }
}

/// The marking still to do across all modules, soonest due first. Returns
/// the module of a row clicked.
fn due_card(ui: &mut Ui, settings: &Settings, modules: &[TaughtModule], today: NaiveDate) -> Option<Uuid> {
    let items = still_to_mark(modules, settings, today);
    let now = items.iter().filter(|i| matches!(i.state, MarkingState::Marking { .. } | MarkingState::Overdue { .. })).count();
    let title = match now {
        0 => "Marks and feedback due".to_string(),
        n => format!("Marks and feedback due · {n} to mark now"),
    };
    let mut clicked = None;
    theme::card(ui, &title, |ui| {
        if items.is_empty() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::CHECK_CIRCLE).size(18.0).color(theme::fg(ui, theme::GREEN)));
                ui.label(
                    RichText::new("Nothing to mark. Give your coursework and exams their dates to see when marks are due.")
                        .color(theme::muted(ui)),
                );
            });
            return;
        }
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            if due_row(ui, settings, item).clicked() {
                clicked = Some(item.module.id);
            }
        }
    });
    clicked
}

fn due_row(ui: &mut Ui, settings: &Settings, item: &DueItem<'_>) -> egui::Response {
    let a = item.assessment;
    let (color, words) = state_style(item.state, settings);
    let due = item.due().unwrap_or_default();
    ui.scope_builder(egui::UiBuilder::new().sense(Sense::click()), |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.horizontal(|ui| {
            dashboard::date_badge(ui, due, color);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(theme::semibold(format!("{} {}", item.module.short(), a.name()))).truncate());
                });
                let when = match a.date {
                    Some(date) => format!("{} {} · {}", kind_icon(a.kind), a.kind.date_label(), date.format("%a %d %b")),
                    None => format!("{} {}", kind_icon(a.kind), a.kind.label()),
                };
                let source = if a.mark_by.is_some() {
                    "marks due on the date set".to_string()
                } else {
                    format!("marks due {} working days on", a.mark_days)
                };
                ui.label(RichText::new(format!("{when} · {source}")).small().color(theme::muted(ui)));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::chip(ui, words, color);
                if let (Some(scripts), Some(fraction)) = (a.scripts, a.progress()) {
                    ui.label(RichText::new(format!("{} of {scripts} marked", a.marked.min(scripts))).small().color(theme::muted(ui)));
                    ui.allocate_ui(egui::vec2(70.0, 6.0), |ui| theme::progress(ui, fraction, theme::GREEN, 6.0));
                }
            });
        });
    })
    .response
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .on_hover_text("Go to the module")
}

/// A module's card: its assessments and where their marking is, or, while
/// edited, its details. Returns where it was drawn.
fn module_card(ui: &mut Ui, settings: &Settings, m: &mut TaughtModule, today: NaiveDate) -> (egui::Rect, CardAction) {
    let edit_id = editing_id(m.id);
    let mut editing = ui.data(|d| d.get_temp::<bool>(edit_id)).unwrap_or(false);
    let mut action = CardAction::None;
    let out = theme::card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.push_id(m.id, |ui| {
            ui.horizontal(|ui| {
                theme::icon_badge(ui, icons::CHALKBOARD_TEACHER, theme::BRASS, 40.0);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(theme::serif(m.title(), 21.0)).truncate());
                    ui.horizontal(|ui| {
                        theme::chip(ui, m.semester.label(), theme::GREY);
                        let (cw, ex) = m.assessments.iter().fold((0, 0), |(c, e), a| match a.kind {
                            AssessmentKind::Coursework => (c + 1, e),
                            AssessmentKind::Exam => (c, e + 1),
                        });
                        let mut parts = Vec::new();
                        if cw > 0 {
                            parts.push(widgets::plural(cw, "coursework"));
                        }
                        if ex > 0 {
                            parts.push(widgets::plural(ex, "exam"));
                        }
                        if !parts.is_empty() {
                            ui.label(RichText::new(parts.join(" · ")).small().color(theme::muted(ui)));
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (text, hover) = if editing {
                        (format!("{}  Done", icons::CHECK), "Finish editing")
                    } else {
                        (format!("{}  Edit", icons::PENCIL_SIMPLE), "Edit the module, its coursework and exams")
                    };
                    if ui.add(egui::Button::new(text).min_size(egui::vec2(0.0, 30.0))).on_hover_text(hover).clicked() {
                        editing = !editing;
                    }
                });
            });
            ui.add_space(8.0);
            if editing {
                action = edit_module(ui, settings, m);
            } else {
                view_module(ui, settings, m, today);
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(edit_id, editing));
    (out.response.rect, action)
}

/// The assessments of a module, with where each one's marking is. The
/// count marked and whether it is returned can be changed here.
fn view_module(ui: &mut Ui, settings: &Settings, m: &mut TaughtModule, today: NaiveDate) {
    if m.assessments.is_empty() {
        ui.label(RichText::new("No coursework or exams yet: click Edit to add them.").italics().color(theme::muted(ui)));
    } else {
        egui::ScrollArea::horizontal().id_salt("assessments").show(ui, |ui| {
            egui::Grid::new("assessments-grid").num_columns(7).spacing([18.0, 10.0]).min_row_height(26.0).show(ui, |ui| {
                for h in ["Assessment", "Date", "Weight", "Marks due", "Marked", "Status", ""] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
                for a in &mut m.assessments {
                    // Cell by cell, so not in a scope of its own: its
                    // widgets' ids follow from the module's and their place.
                    assessment_row(ui, settings, a, today);
                    ui.end_row();
                }
            });
        });
    }
    if let Some(sum) = m.weights_off() {
        ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} The weights add up to {sum}%, not 100%", icons::WARNING));
    }
    if !m.notes.trim().is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(icons::NOTE).color(theme::muted(ui)));
            ui.add(egui::Label::new(RichText::new(m.notes.trim()).color(theme::muted(ui))).wrap());
        });
    }
}

fn assessment_row(ui: &mut Ui, settings: &Settings, a: &mut Assessment, today: NaiveDate) {
    let state = a.state(settings, today);
    let muted = theme::muted(ui);
    ui.horizontal(|ui| {
        ui.label(RichText::new(kind_icon(a.kind)).size(16.0).color(muted)).on_hover_text(a.kind.label());
        let title = if a.done { RichText::new(a.name()).color(muted) } else { theme::semibold(a.name()) };
        ui.label(title);
    });
    match a.date {
        Some(date) => ui.label(date.format("%a %d %b %Y").to_string()).on_hover_text(a.kind.date_label()),
        None => ui.label(RichText::new("not set").color(muted)),
    };
    match a.weight {
        Some(w) => ui.label(format!("{w}%")),
        None => ui.label(RichText::new("—").color(muted)),
    };
    let due = a.marks_due(settings);
    let how = if a.mark_by.is_some() {
        "The date set for this assessment".to_string()
    } else {
        format!("{} working days after the {}", a.mark_days, a.kind.date_label().to_lowercase())
    };
    match due {
        Some(due) => ui.label(theme::semibold(due.format("%a %d %b %Y").to_string())).on_hover_text(how),
        None => ui.label(RichText::new("once the date is set").color(muted)),
    };
    ui.horizontal(|ui| match a.scripts {
        Some(scripts) => {
            ui.add(egui::DragValue::new(&mut a.marked).range(0..=scripts)).on_hover_text("How many are marked");
            ui.label(RichText::new(format!("of {scripts}")).color(muted));
            if let Some(fraction) = a.progress() {
                ui.allocate_ui(egui::vec2(60.0, 6.0), |ui| theme::progress(ui, fraction, theme::GREEN, 6.0));
            }
        }
        None => {
            ui.label(RichText::new("—").color(muted)).on_hover_text("Give the number of scripts under Edit to keep count");
        }
    });
    let (color, words) = state_style(state, settings);
    theme::chip(ui, words, color);
    ui.checkbox(&mut a.done, "Returned").on_hover_text("Marks and feedback returned to the students");
}

/// The details of a module and its assessments, to change.
fn edit_module(ui: &mut Ui, settings: &Settings, m: &mut TaughtModule) -> CardAction {
    let mut action = CardAction::None;
    widgets::form_grid(ui, "module-form", |ui| {
        ui.label("Code");
        ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut m.code).hint_text("EEE123"));
        ui.end_row();
        ui.label("Name");
        widgets::text_field(ui, &mut m.name, "Module name");
        ui.end_row();
        ui.label("Semester");
        ui.horizontal(|ui| {
            for sem in Semester::ALL {
                ui.selectable_value(&mut m.semester, sem, sem.label());
            }
        });
        ui.end_row();
        ui.label("Notes");
        widgets::notes(ui, &mut m.notes, "Co-teachers, the marking scheme, where scripts are…");
        ui.end_row();
    });
    ui.add_space(6.0);
    ui.label(RichText::new("Coursework and exams").strong());
    if !m.assessments.is_empty() {
        egui::ScrollArea::horizontal().id_salt("assessments-edit").show(ui, |ui| {
            egui::Grid::new("assessments-edit-grid").num_columns(7).spacing([8.0, 6.0]).show(ui, |ui| {
                for h in ["Kind", "Title", "Deadline or exam", "Weight", "Marks and feedback due", "Scripts", ""] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
                for a in &mut m.assessments {
                    ui.push_id(a.id, |ui| {
                        egui::ComboBox::from_id_salt("kind").selected_text(a.kind.label()).width(100.0).show_ui(ui, |ui| {
                            for kind in AssessmentKind::ALL {
                                ui.selectable_value(&mut a.kind, kind, kind.label());
                            }
                        });
                    });
                    ui.push_id((a.id, "title"), |ui| {
                        ui.add_sized([150.0, 22.0], egui::TextEdit::singleline(&mut a.title).hint_text(a.kind.label()));
                    });
                    widgets::opt_date(ui, (a.id, "date"), &mut a.date);
                    ui.push_id((a.id, "weight"), |ui| {
                        ui.horizontal(|ui| {
                            let mut has_weight = a.weight.is_some();
                            if ui.checkbox(&mut has_weight, "").on_hover_text("Share of the module mark").changed() {
                                a.weight = has_weight.then_some(0);
                            }
                            if let Some(w) = &mut a.weight {
                                ui.add(egui::DragValue::new(w).range(0..=100).suffix("%"));
                            }
                        });
                    });
                    // So many working days on, or a date of its own.
                    ui.push_id((a.id, "marks-due"), |ui| {
                        ui.horizontal(|ui| {
                            if a.mark_by.is_some() {
                                // Cleared, it goes back to the working days.
                                widgets::opt_date(ui, "mark-by", &mut a.mark_by);
                                ui.label(RichText::new("date set").small().color(theme::muted(ui)))
                                    .on_hover_text("Clear it to go back to working days after the deadline");
                                return;
                            }
                            ui.add(egui::DragValue::new(&mut a.mark_days).range(0..=60).suffix(" working days"))
                                .on_hover_text("After the deadline or exam, by the regulations");
                            let due = a.marks_due(settings);
                            let text = due.map_or("once dated".to_string(), |d| format!("→ {}", d.format("%a %d %b")));
                            ui.label(RichText::new(text).color(theme::muted(ui)));
                            let button = egui::Button::new(RichText::new(icons::CALENDAR_BLANK).color(theme::muted(ui)))
                                .small()
                                .frame_when_inactive(false);
                            if ui.add(button).on_hover_text("Set a date instead, such as an exam board's").clicked() {
                                a.mark_by = Some(due.unwrap_or_else(widgets::today));
                            }
                        });
                    });
                    ui.push_id((a.id, "scripts"), |ui| {
                        ui.horizontal(|ui| {
                            let mut has_scripts = a.scripts.is_some();
                            if ui.checkbox(&mut has_scripts, "").on_hover_text("How many scripts or submissions to mark").changed() {
                                a.scripts = has_scripts.then_some(a.marked.max(1));
                            }
                            if let Some(n) = &mut a.scripts {
                                ui.add(egui::DragValue::new(n).range(1..=2000));
                            }
                        });
                    });
                    if theme::trash_button(ui).on_hover_text("Remove").clicked() {
                        action = CardAction::RemoveAssessment(a.id);
                    }
                    ui.end_row();
                }
            });
        });
    }
    if let Some(sum) = m.weights_off() {
        ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} The weights add up to {sum}%, not 100%", icons::WARNING));
    }
    ui.horizontal(|ui| {
        if ui.button(format!("{} Coursework", icons::PLUS)).clicked() {
            m.assessments.push(Assessment::new(AssessmentKind::Coursework));
        }
        if ui.button(format!("{} Exam", icons::PLUS)).clicked() {
            m.assessments.push(Assessment::new(AssessmentKind::Exam));
        }
        let by_date = |a: &Assessment| (a.date.is_none(), a.date);
        if m.assessments.len() > 1 {
            let sorted = m.assessments.is_sorted_by_key(by_date);
            if ui
                .add_enabled(!sorted, egui::Button::new(format!("{} Sort by date", icons::SORT_ASCENDING)))
                .on_hover_text(if sorted { "Already in order of date" } else { "Put them in order of their dates" })
                .clicked()
            {
                m.assessments.sort_by_key(by_date);
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::remove_button(ui, format!("{} Remove module", icons::TRASH)).clicked() {
                action = CardAction::Remove;
            }
        });
    });
    ui.add(
        egui::Label::new(
            RichText::new(format!(
                "Marks and feedback are due {MARKING_WORKING_DAYS} working days after the deadline or exam, by the \
                 regulations. Weekends and the vacations in Settings › Academic year don't count, and a deadline on one \
                 counts from the next working day; a week without lectures is a working week. Give a date instead when \
                 marks are due on another day, such as an exam board's."
            ))
            .small()
            .color(theme::muted(ui)),
        )
        .wrap(),
    );
    action
}

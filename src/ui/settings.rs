//! Settings: academic calendar, courses, module/coursework templates,
//! deadlines of external programmes, invitations, privacy, security, key
//! file and about.

use std::collections::HashMap;

use chrono::NaiveDate;
use egui::{RichText, Ui};
use zeroize::Zeroizing;

use crate::model::{
    Break, BreakKind, BrLevel, BrRule, CourseworkTemplate, MARKING_WORKING_DAYS, Markers, Module, PLACEMENT_MODULE, Programme, Semester, Settings,
    VISIT_REMINDER_DAYS, default_br_rules, working_days_after,
};
use crate::storage;
use crate::ui::{icons, palette, theme, widgets};

#[derive(Default)]
pub struct PasswordForm {
    pub current: Zeroizing<String>,
    pub new: Zeroizing<String>,
    pub confirm: Zeroizing<String>,
    pub message: Option<(bool, String)>,
}

#[derive(Default)]
pub struct KeyFileForm {
    pub password: Zeroizing<String>,
    pub message: Option<(bool, String)>,
}

/// What the Security and Key file cards show and edit.
pub struct Security<'a> {
    pub data_path: &'a str,
    pub key_file_on: bool,
    pub weak_password: bool,
    pub password: &'a mut PasswordForm,
    pub key_file: &'a mut KeyFileForm,
    pub backup_copy: Option<&'a storage::BackupCopy>,
    /// How the last thing asked of the backup copy went.
    pub backup_message: &'a Option<(bool, String)>,
    /// Password work running in the background, if any.
    pub working: Option<Working>,
}

/// Slow password work running in the background, by the card it is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Working {
    Password,
    /// With what is being done.
    KeyFile(&'static str),
}

/// A spinner and what it is waiting for.
fn working_note(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.spinner();
        ui.label(RichText::new(text).color(theme::muted(ui)));
    });
}

pub enum SettingsAction {
    None,
    ChangePassword,
    AddKeyFile,
    RemoveKeyFile,
    ExportIcs,
    ChooseBackupFolder,
    BackupNow,
    StopBackup,
    /// Start a new academic year, which asks about last year's students and dates.
    NewYear,
}

/// The dates of an academic year that can be edited: in Settings, and when
/// a new year starts.
pub struct YearDates<'a> {
    /// Week 1 starts, teaching ends.
    pub sem1: (&'a mut Option<NaiveDate>, &'a mut Option<NaiveDate>),
    pub sem2: (&'a mut Option<NaiveDate>, &'a mut Option<NaiveDate>),
    pub summer: (&'a mut Option<NaiveDate>, &'a mut Option<NaiveDate>),
    /// For the default end of teaching, which leaves out vacation weeks.
    pub breaks: &'a [Break],
}

/// Rows of a `form_grid` for the semesters' dates and the summer semester.
pub fn year_dates(ui: &mut Ui, salt: &str, dates: YearDates<'_>) {
    let YearDates { sem1, sem2, summer, breaks } = dates;
    for (label, (start, end)) in [("Semester 1", sem1), ("Semester 2", sem2)] {
        ui.label(format!("{label} – week 1 starts"));
        widgets::opt_date(ui, (salt, label, "start"), start);
        ui.end_row();
        ui.label(format!("{label} – teaching ends"));
        ui.horizontal(|ui| {
            if end.is_some() {
                widgets::opt_date(ui, (salt, label, "end"), end);
            } else if let Some(start) = *start {
                let default = Settings::default_teaching_end(start, breaks);
                ui.label(format!("{} (Friday of week 12)", widgets::fmt_date(Some(default))));
                if ui.small_button("Change…").clicked() {
                    *end = Some(default);
                }
            } else {
                ui.label(RichText::new("set week 1 first").color(theme::muted(ui)));
            }
        });
        ui.end_row();
    }
    let (start, end) = summer;
    ui.label("Summer semester").on_hover_text("When MSc students often do their project. There are no lectures.");
    ui.horizontal(|ui| {
        widgets::opt_date(ui, (salt, "summer-start"), start);
        ui.label("to");
        widgets::opt_date(ui, (salt, "summer-end"), end);
        if let (Some(from), Some(to)) = (*start, *end)
            && to < from
        {
            ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} ends before it starts", icons::WARNING));
        }
    });
    ui.end_row();
}

/// The vacations and weeks without lectures of a year.
pub fn holidays_editor(ui: &mut Ui, salt: &str, breaks: &mut Vec<Break>) {
    ui.add_space(6.0);
    ui.label(theme::semibold("Holidays"));
    ui.add(
        egui::Label::new(
            RichText::new(
                "In a vacation the teaching weeks stop counting and resume after it, and repeating meetings skip it. \
                 A week without lectures (revision week, say) keeps research meetings going; project and advisee meetings stay in the teaching weeks.",
            )
            .small()
            .color(theme::muted(ui)),
        )
        .wrap_mode(egui::TextWrapMode::Wrap),
    );
    let mut remove = None;
    let mut swap = None;
    let count = breaks.len();
    if !breaks.is_empty() {
        egui::Grid::new((salt, "holidays-grid")).num_columns(6).spacing([10.0, 6.0]).show(ui, |ui| {
            for h in ["Name", "From", "To", "Kind", "", ""] {
                ui.label(RichText::new(h).small().color(theme::muted(ui)));
            }
            ui.end_row();
            for (i, b) in breaks.iter_mut().enumerate() {
                ui.push_id((salt, b.id), |ui| {
                    ui.add_sized([180.0, 22.0], egui::TextEdit::singleline(&mut b.name).hint_text("Name"));
                });
                let before = b.start;
                widgets::opt_date(ui, (salt, b.id, "from"), &mut b.start);
                if b.end.is_none() && b.start != before {
                    b.end = b.start;
                }
                ui.horizontal(|ui| {
                    widgets::opt_date(ui, (salt, b.id, "to"), &mut b.end);
                    if let (Some(from), Some(to)) = (b.start, b.end)
                        && to < from
                    {
                        ui.colored_label(theme::fg(ui, theme::AMBER), icons::WARNING).on_hover_text("Ends before it starts");
                    }
                });
                egui::ComboBox::from_id_salt((salt, b.id, "kind"))
                    .selected_text(b.kind.label())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for kind in BreakKind::ALL {
                            ui.selectable_value(&mut b.kind, kind, kind.label()).on_hover_text(kind.hint());
                        }
                    })
                    .response
                    .on_hover_text(b.kind.hint());
                ui.push_id((salt, b.id, "move"), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let arrow = |ui: &mut Ui, icon: &str, enabled: bool, hover: &str| {
                            let button = egui::Button::new(RichText::new(icon).color(theme::muted(ui))).small().frame_when_inactive(false);
                            ui.add_enabled(enabled, button).on_hover_text(hover).clicked()
                        };
                        if arrow(ui, icons::CARET_UP, i > 0, "Move up") {
                            swap = Some((i - 1, i));
                        }
                        if arrow(ui, icons::CARET_DOWN, i + 1 < count, "Move down") {
                            swap = Some((i, i + 1));
                        }
                    });
                });
                if theme::trash_button(ui).on_hover_text("Remove holiday").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    }
    if let Some((a, b)) = swap {
        breaks.swap(a, b);
    }
    if let Some(i) = remove {
        breaks.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.button(format!("{} Add holiday", icons::PLUS)).clicked() {
            breaks.push(Break::default());
        }
        if breaks.len() > 1 {
            let sorted = breaks.is_sorted_by_key(chronological);
            if ui
                .add_enabled(!sorted, egui::Button::new(format!("{} Sort by date", icons::SORT_ASCENDING)))
                .on_hover_text(if sorted { "Already in order of date" } else { "Put the holidays in order of their dates; those without a date go last" })
                .clicked()
            {
                breaks.sort_by_key(chronological);
            }
        }
    });
}

/// Order of holidays by date: by start, then end; those without dates last.
fn chronological(b: &Break) -> (bool, Option<NaiveDate>, Option<NaiveDate>) {
    (b.start.is_none(), b.start, b.end)
}

/// Choices for locking after a while without use (minutes; 0 = never).
const AUTO_LOCK_CHOICES: [u32; 7] = [2, 5, 10, 15, 30, 60, 0];

fn auto_lock_label(minutes: u32) -> String {
    match minutes {
        0 => "Never".into(),
        m => format!("After {m} minutes without use"),
    }
}

/// Settings is shown with a list of its cards beside them from this width
/// of page on.
const CONTENTS_FROM: f32 = 860.0;
const CONTENTS_WIDTH: f32 = 180.0;
const CONTENTS_GAP: f32 = 32.0;
/// Temporary-data keys: the card to scroll to, and the card last gone to.
const GOTO: &str = "settings-goto";
const CHOSEN: &str = "settings-chosen";

/// The cards of Settings, listed beside them so that one can be gone to
/// with a click; the one being read is marked.
struct Contents {
    /// Each card's title and where it was drawn this frame.
    cards: Vec<(&'static str, egui::Rect)>,
    /// The card clicked in the list last frame, to scroll to.
    goto: Option<&'static str>,
}

impl Contents {
    fn card<R>(&mut self, ui: &mut Ui, title: &'static str, add: impl FnOnce(&mut Ui) -> R) -> R {
        if !self.cards.is_empty() {
            ui.add_space(8.0);
        }
        let out = ui.scope(|ui| theme::card(ui, title, add));
        let rect = out.response.rect;
        if self.goto == Some(title) {
            ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, 8.0)), Some(egui::Align::TOP));
        }
        self.cards.push((title, rect));
        out.inner
    }

    /// The list, in `rect`, which stays put while the cards scroll.
    fn list(&self, ui: &mut Ui, rect: egui::Rect) {
        use egui::{Align2, CornerRadius, FontId, Sense, Stroke, vec2};
        let view = ui.clip_rect();
        let chosen = ui.data(|d| d.get_temp::<&'static str>(egui::Id::unique(CHOSEN)));
        // The card at the top of the page; but the last cards can't be
        // scrolled up there, so at the end the one clicked is marked.
        let at_end = self.cards.last().is_some_and(|(_, r)| r.bottom() <= view.bottom() + 1.0);
        let reading = self.cards.iter().rev().find(|(_, r)| r.top() <= view.top() + 40.0).or(self.cards.first()).map(|c| c.0);
        let current = match chosen {
            Some(t) if at_end && self.cards.iter().any(|(n, r)| *n == t && r.intersects(view)) => Some(t),
            _ => reading,
        };
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
        ui.spacing_mut().item_spacing.y = 0.0;
        theme::card_title(&mut ui, "On this page");
        let top = ui.cursor().top();
        let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let mut marked = None;
        for (title, _) in &self.cards {
            let name = title.trim_end_matches(" (optional)");
            let (r, resp) = ui.allocate_exact_size(vec2(rect.width(), 28.0), Sense::click());
            let here = current == Some(*title);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Link, true, here, name));
            if theme::pointed(&resp) {
                ui.painter().rect_filled(r.with_min_x(r.left() + 6.0), CornerRadius::same(6), ui.visuals().widgets.hovered.weak_bg_fill);
            }
            let (font, color) = if here {
                (theme::semibold_font(13.0), theme::ink(&ui))
            } else if theme::pointed(&resp) {
                (FontId::proportional(13.0), theme::ink(&ui))
            } else {
                (FontId::proportional(13.0), theme::muted(&ui))
            };
            ui.painter().text(egui::pos2(r.left() + 14.0, r.center().y), Align2::LEFT_CENTER, name, font, color);
            if here {
                marked = Some(r.y_range());
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                ui.data_mut(|d| {
                    d.insert_temp(egui::Id::unique(GOTO), *title);
                    d.insert_temp(egui::Id::unique(CHOSEN), *title);
                });
            }
        }
        let painter = ui.painter();
        painter.vline(rect.left(), top..=ui.cursor().top(), Stroke::new(1.0, line));
        if let Some(y) = marked {
            painter.vline(rect.left(), y.shrink(4.0), Stroke::new(2.0, theme::fg(&ui, theme::accent())));
        }
    }
}

/// `in_use` counts the project students on each course (by id).
pub fn show(
    ui: &mut Ui,
    settings: &mut Settings,
    in_use: &HashMap<String, usize>,
    security: Security<'_>,
) -> SettingsAction {
    let mut action = SettingsAction::None;
    let Security { data_path, key_file_on, weak_password, password: pw, key_file: kf, backup_copy, backup_message, working } =
        security;
    let idle = working.is_none();
    theme::page_header(ui, "Settings", "Academic year, courses, calendar, appearance, security and version", |_| {});
    let goto = ui.data_mut(|d| d.remove_temp::<&'static str>(egui::Id::unique(GOTO)));
    let mut contents = Contents { cards: Vec::new(), goto };
    egui::ScrollArea::vertical().id_salt("settings-page").auto_shrink(false).show(ui, |ui| {
        // Beside the cards, when there's room, a list of them to go to.
        let wide = ui.available_width() >= CONTENTS_FROM;
        let width = if wide { (ui.available_width() - CONTENTS_WIDTH - CONTENTS_GAP).min(920.0) } else { 920.0 };
        let left = ui.max_rect().left();
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 14.0;
        contents.card(ui, "Academic year", |ui| {
            widgets::form_grid(ui, "year-grid", |ui| {
                ui.label("Academic year");
                ui.horizontal(|ui| {
                    ui.label(theme::semibold(&settings.academic_year));
                    if ui
                        .button("Start new academic year…")
                        .on_hover_text("Archive last year's students and set this year's dates")
                        .clicked()
                    {
                        action = SettingsAction::NewYear;
                    }
                });
                ui.end_row();
                year_dates(
                    ui,
                    "settings",
                    YearDates {
                        sem1: (&mut settings.sem1_start, &mut settings.sem1_teaching_end),
                        sem2: (&mut settings.sem2_start, &mut settings.sem2_teaching_end),
                        summer: (&mut settings.summer_start, &mut settings.summer_end),
                        breaks: &settings.breaks,
                    },
                );
            });
            holidays_editor(ui, "settings", &mut settings.breaks);
            ui.add_space(6.0);
            ui.label(
                RichText::new("Coursework set by teaching week is due at the start of that week (Monday if week 1 starts on a Monday); vacation weeks aren't counted. Give an explicit date to override. Repeating meetings with project students and advisees run until teaching ends (the 12 teaching weeks), and research meetings through a week without lectures straight after it, not until the end of exams; those starting in the summer semester run until it ends.")
                    .small()
                    .color(theme::muted(ui)),
            );
        });

        contents.card(ui, "Courses", |ui| {
            courses_editor(ui, &mut settings.programmes, in_use);
        });

        contents.card(ui, "Modules & coursework", |ui| {
            ui.label(
                RichText::new("Each module applies to one or more courses. SUST modules are kept separate so their dates and coursework can differ.")
                    .small()
                    .color(theme::muted(ui)),
            );
            let starts = (settings.sem1_start, settings.sem2_start);
            let breaks = settings.breaks.clone();
            let programmes = settings.programmes.clone();
            let mut remove_module = None;
            for (mi, module) in settings.modules.iter_mut().enumerate() {
                ui.push_id(module.id, |ui| {
                    let header = format!("{} – {} ({})", module.code, module.name, module.semester.label());
                    egui::CollapsingHeader::new(RichText::new(header).strong())
                        .id_salt("mod")
                        .show(ui, |ui| {
                            let start = match module.semester {
                                Semester::S1 | Semester::FullYear => starts.0,
                                Semester::S2 => starts.1,
                            };
                            if module_editor(ui, module, &programmes, start, &breaks) {
                                remove_module = Some(mi);
                            }
                        });
                });
            }
            if let Some(i) = remove_module {
                settings.modules.remove(i);
            }
            if ui.button(format!("{} Add module", icons::PLUS)).clicked() {
                settings.modules.push(Module::default());
            }
        });

        contents.card(ui, "Marking deadlines", |ui| {
            widgets::form_grid(ui, "marking-deadlines-grid", |ui| {
                ui.label("Remind me");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut settings.marking_reminder_days).range(0..=30));
                    ui.label(if settings.marking_reminder_days == 1 { "day before marks are due" } else { "days before marks are due" });
                });
                ui.end_row();
                ui.label("MSc dissertations due");
                widgets::opt_date(ui, "msc-mark-by", &mut settings.msc_mark_by);
                ui.end_row();
                ui.label("Placement reports due");
                widgets::opt_date(ui, "placement-report-mark-by", &mut settings.placement_report_mark_by);
                ui.end_row();
            });
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "The dashboard reminds you of work you haven't marked yet: your project students' once it is \
                         submitted, and that of the students you mark without supervising them. When the marks of each \
                         coursework are due is set with the module, under Modules & coursework. The dates above are for \
                         MSc dissertations and placement reports; a student's own date can be set in their Marking section.",
                    )
                    .small()
                    .color(theme::muted(ui)),
                )
                .wrap_mode(egui::TextWrapMode::Wrap),
            );
        });

        contents.card(ui, "Pending modules", |ui| {
            widgets::form_grid(ui, "pending-modules-grid", |ui| {
                ui.label("Course director from");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut settings.course_director_from).range(1..=20));
                    ui.label("modules");
                });
                ui.end_row();
                ui.label("Head of School from");
                ui.horizontal(|ui| {
                    let from = settings.course_director_from;
                    ui.add(egui::DragValue::new(&mut settings.head_of_school_from).range(from..=20));
                    ui.label("modules");
                });
                ui.end_row();
            });
            ui.label(
                RichText::new("With fewer pending modules than these, a student only needs to talk to their advisor.")
                    .small()
                    .color(theme::muted(ui)),
            );
        });

        contents.card(ui, "External programmes", |ui| {
            br_rules_editor(ui, &mut settings.br_rules);
        });

        contents.card(ui, "Invitations", |ui| {
            widgets::form_grid(ui, "invite-grid", |ui| {
                ui.label("Your name");
                widgets::text_field(ui, &mut settings.my_name, "Shown to students as the organiser");
                ui.end_row();
                ui.label("Your email");
                ui.vertical(|ui| {
                    widgets::text_field(ui, &mut settings.my_email, "name@ulster.ac.uk");
                    let email = settings.my_email.trim();
                    if !email.is_empty() && !crate::ics::valid_email(email) {
                        ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} This doesn't look like an email address", icons::WARNING));
                    }
                });
                ui.end_row();
                ui.label("Teams link (optional)");
                ui.vertical(|ui| {
                    widgets::text_field(ui, &mut settings.teams_link, "Reusable Teams meeting link");
                    let link = settings.teams_link.trim();
                    if !link.is_empty() && !crate::ics::valid_link(link) {
                        ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} This doesn't look like a link", icons::WARNING));
                    }
                });
                ui.end_row();
            });
            ui.label(
                RichText::new("“Invite file…” on a meeting or visit saves a one-event .ics: upload it in Outlook (Add calendar › Upload from file), open the event and Send. For Teams meetings the link above is included; without one, turn on “Teams meeting” in Outlook before sending.")
                    .small()
                    .color(theme::muted(ui)),
            );
            ui.label(
                RichText::new("These details are stored in the encrypted data file. Invite files themselves are not encrypted and contain your and the student's email addresses.")
                    .small()
                    .color(theme::muted(ui)),
            );
        });

        contents.card(ui, "Calendar", |ui| {
            widgets::form_grid(ui, "calendar-grid", |ui| {
                ui.label("Weeks start on");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut settings.week_starts_sunday, false, "Monday");
                    ui.selectable_value(&mut settings.week_starts_sunday, true, "Sunday");
                });
                ui.end_row();
                ui.label("Dashboard look-ahead");
                ui.add(egui::DragValue::new(&mut settings.upcoming_days).range(1..=120).suffix(" days"))
                    .on_hover_text("How far ahead Upcoming on the dashboard looks");
                ui.end_row();
            });
            ui.add_space(6.0);
            if ui.button(format!("{} Export calendar (.ics)…", icons::EXPORT)).clicked() {
                action = SettingsAction::ExportIcs;
            }
            ui.label(
                RichText::new("Exports meetings, visits and coursework deadlines for Outlook / Google Calendar. The exported file is not encrypted. To bring events in from another calendar, use Import on the Calendar page.")
                    .small()
                    .color(theme::muted(ui)),
            );
        });

        contents.card(ui, "Appearance", |ui| {
            widgets::form_grid(ui, "look-grid", |ui| {
                ui.label("Mode");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut settings.dark_mode, false, format!("{} Light", icons::SUN));
                    ui.selectable_value(&mut settings.dark_mode, true, format!("{} Dark", icons::MOON));
                });
                ui.end_row();
                ui.label("Palette");
                palette_picker(ui);
                ui.end_row();
                ui.label("Size");
                ui_scale_slider(ui);
                ui.end_row();
            });
            ui.label(
                RichText::new("Kept on this computer, not in the data file: each screen may want its own.")
                    .small()
                    .color(theme::muted(ui)),
            );
        });

        contents.card(ui, "Privacy", |ui| {
            ui.checkbox(&mut settings.start_private, "Hide names when Supervisor opens")
                .on_hover_text("Start in privacy mode, as if “Hide names” on the dashboard had been clicked. “Show names” shows them.");
            ui.checkbox(&mut settings.hide_external_ids, "Hide the registration numbers of external students");
            ui.add_enabled_ui(settings.hide_external_ids, |ui| {
                ui.checkbox(&mut settings.reveal_needs_password, "Ask for the password to reveal a registration number");
            });
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "An external student's registration number may be a national ID, such as a Brazilian CPF \
                         or a National Insurance number. With this option it is shown as dots in lists and in the \
                         student's details until you click “Reveal”. It is never put in calendar or invite files.",
                    )
                    .small()
                    .color(theme::muted(ui)),
                )
                .wrap_mode(egui::TextWrapMode::Wrap),
            );
        });

        contents.card(ui, "Security", |ui| {
            ui.label(format!("Data file: {data_path}"));
            ui.label(
                RichText::new("Encrypted with Argon2id + XChaCha20-Poly1305. Keeps a backup of the file as it was when you unlocked it, or last clicked Save (.bak).")
                    .small()
                    .color(theme::muted(ui)),
            );
            ui.add_space(6.0);
            widgets::form_grid(ui, "lock-grid", |ui| {
                ui.label("Lock automatically");
                egui::ComboBox::from_id_salt("auto-lock")
                    .selected_text(auto_lock_label(settings.auto_lock_minutes))
                    .show_ui(ui, |ui| {
                        for minutes in AUTO_LOCK_CHOICES {
                            ui.selectable_value(&mut settings.auto_lock_minutes, minutes, auto_lock_label(minutes));
                        }
                    });
                ui.end_row();
                ui.label("Save changes");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut settings.manual_save, false, "Automatically");
                    ui.selectable_value(&mut settings.manual_save, true, "Only when I click Save");
                });
                ui.end_row();
            });
            ui.label(
                RichText::new("Locking saves your changes and closes the data; your password opens it again.")
                    .small()
                    .color(theme::muted(ui)),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Manual saving suits a data file in a synced folder (OneDrive, Dropbox) whose sync service keeps \
                         it from saving, with “Changed somewhere else”. Save with Ctrl+S or the Save button at the bottom \
                         of the sidebar. Locking still saves, and closing the window asks before leaving changes unsaved.",
                    )
                    .small()
                    .color(theme::muted(ui)),
                )
                .wrap_mode(egui::TextWrapMode::Wrap),
            );
            ui.add_space(6.0);
            ui.label(RichText::new("Change password").strong());
            if weak_password {
                ui.colored_label(
                    theme::fg(ui, theme::AMBER),
                    format!("{} Your password is easier to guess than Supervisor now allows. Please choose a new one.", icons::WARNING),
                );
            }
            widgets::form_grid(ui, "pw-grid", |ui| {
                for (label, field) in [
                    ("Current password", &mut pw.current),
                    ("New password", &mut pw.new),
                    ("Confirm new password", &mut pw.confirm),
                ] {
                    ui.label(label);
                    widgets::password_field(ui, egui::TextEdit::singleline(&mut **field).desired_width(240.0));
                    ui.end_row();
                }
            });
            ui.label(
                RichText::new(format!(
                    "At least {} characters – a short sentence you'll remember works well.",
                    storage::MIN_PASSWORD_LEN
                ))
                .small()
                .color(theme::muted(ui)),
            );
            if ui.add_enabled(idle, egui::Button::new("Change password")).clicked() {
                action = SettingsAction::ChangePassword;
            }
            if working == Some(Working::Password) {
                working_note(ui, "Changing the password…");
            } else if let Some((ok, msg)) = &pw.message {
                ui.colored_label(theme::fg(ui, if *ok { theme::GREEN } else { theme::RED }), msg);
            }
        });

        contents.card(ui, "Backup copy (optional)", |ui| {
            if let Some(next) = backup_card(ui, backup_copy, backup_message) {
                action = next;
            }
        });

        contents.card(ui, "Key file (optional)", |ui| {
            if key_file_on {
                ui.colored_label(
                    theme::fg(ui, theme::GREEN),
                    format!("{} On – this data file opens only with your password and the key file on this computer.", icons::KEY),
                );
            } else {
                ui.label("Off – your password alone opens this data file.");
            }
            ui.label(
                RichText::new(
                    "A key file is a small file kept on each computer you use, never next to the data file. \
                     With it, a copy of your data file is useless to anyone who doesn't also have the key file, \
                     even if they guess your password. Use it if your data file is in a synced or shared folder.",
                )
                .small()
                .color(theme::muted(ui)),
            );
            ui.label(
                RichText::new(
                    "You copy it once to each computer you use and keep a backup, for example on a USB stick or in a \
                     password manager. If every copy is lost, your data can't be opened.",
                )
                .small()
                .color(theme::muted(ui)),
            );
            if let Some(path) = storage::key_file_path() {
                ui.label(
                    RichText::new(format!("Key file location on this computer: {}", path.display()))
                        .small()
                        .color(theme::muted(ui)),
                );
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Your password");
                widgets::password_field(ui, egui::TextEdit::singleline(&mut *kf.password).desired_width(200.0));
                if key_file_on {
                    if ui.add_enabled(idle, egui::Button::new("Remove key file")).clicked() {
                        action = SettingsAction::RemoveKeyFile;
                    }
                } else if ui.add_enabled(idle, egui::Button::new(format!("{}  Add key file…", icons::KEY))).clicked() {
                    action = SettingsAction::AddKeyFile;
                }
            });
            if let Some(Working::KeyFile(what)) = working {
                working_note(ui, what);
            } else if let Some((ok, msg)) = &kf.message {
                ui.colored_label(theme::fg(ui, if *ok { theme::GREEN } else { theme::RED }), msg);
            }
        });

        contents.card(ui, "About", |ui| {
            ui.horizontal(|ui| {
                theme::icon_badge(ui, icons::GRADUATION_CAP, theme::accent(), 40.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::serif("Supervisor", 21.0));
                    ui.label(RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION"))).color(theme::muted(ui)));
                });
            });
            ui.add_space(4.0);
            ui.label("Tracks project students, placement visits and studies advisees.");
            ui.hyperlink_to(format!("{} github.com/g-machado-uu/supervisor", icons::ARROW_RIGHT), "https://github.com/g-machado-uu/supervisor");
            ui.label(
                RichText::new("Built with egui. Fonts: Inter and DM Serif Display (SIL Open Font License). Icons: Phosphor (MIT).")
                    .small()
                    .color(theme::muted(ui)),
            );
        });
        // A card can be wider than asked for (a module's coursework table,
        // say): the list goes beside the widest, and is left out when that
        // leaves no room for it.
        let view = ui.clip_rect();
        let x = ui.min_rect().right().max(left + width) + CONTENTS_GAP;
        if wide && x + CONTENTS_WIDTH <= view.right() {
            let rect = egui::Rect::from_min_size(egui::pos2(x, view.top() + 4.0), egui::vec2(CONTENTS_WIDTH, view.height() - 4.0));
            contents.list(ui, rect);
        }
    });
    action
}

/// Where the extra copy of the data file goes, and how it is doing.
fn backup_card(ui: &mut Ui, copy: Option<&storage::BackupCopy>, message: &Option<(bool, String)>) -> Option<SettingsAction> {
    let mut action = None;
    match copy {
        Some(copy) => {
            ui.colored_label(theme::fg(ui, theme::GREEN), format!("{} On – every save also goes to:", icons::FLOPPY_DISK));
            ui.label(copy.file.display().to_string());
            let last = copy.saved.map_or_else(
                || "Not written yet.".to_string(),
                |time| format!("Last written {}.", chrono::DateTime::<chrono::Local>::from(time).format("%a %d %b %Y at %H:%M")),
            );
            ui.label(RichText::new(last).small().color(theme::muted(ui)));
            if let Some(problem) = &copy.problem {
                ui.colored_label(
                    theme::fg(ui, theme::RED),
                    format!("{} The copy couldn't be saved: {problem} Your data file is still saved as usual.", icons::WARNING),
                );
            }
        }
        None => {
            ui.label("Off – the only backup is the one next to your data file.");
        }
    }
    ui.label(
        RichText::new(
            "Choose a folder on another drive, a USB stick or a synced folder. Each save then also replaces a copy of \
             your data file there, so a problem with one disk doesn't take both. It is just as encrypted, and opens with \
             the same password and key file: on the unlock screen, use Open another file. The folder is remembered on \
             this computer only. Don't keep a backup of your key file in it.",
        )
        .small()
        .color(theme::muted(ui)),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if copy.is_some() {
            if ui.button(format!("{} Back up now", icons::FLOPPY_DISK)).clicked() {
                action = Some(SettingsAction::BackupNow);
            }
            if ui.button("Change folder…").clicked() {
                action = Some(SettingsAction::ChooseBackupFolder);
            }
            if ui.button("Turn off").clicked() {
                action = Some(SettingsAction::StopBackup);
            }
        } else if ui.button(format!("{} Choose folder…", icons::FLOPPY_DISK)).clicked() {
            action = Some(SettingsAction::ChooseBackupFolder);
        }
    });
    if let Some((ok, msg)) = message {
        ui.colored_label(theme::fg(ui, if *ok { theme::GREEN } else { theme::RED }), msg);
    }
    action
}

/// The size of everything on screen, kept on this computer only. Applied
/// when the slider is let go, so the slider doesn't move under the pointer.
/// A small picture of each palette, in the current mode, named beneath;
/// a click uses it.
fn palette_picker(ui: &mut Ui) {
    use egui::{CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, vec2};
    let dark = ui.visuals().dark_mode;
    // Top-aligned: centred, the pictures would hang below their row.
    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP).with_main_wrap(true), |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (i, p) in palette::PALETTES.iter().enumerate() {
            let s = if dark { &p.dark } else { &p.light };
            let chosen = palette::index() == i;
            let clicked = ui
                .vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let (shot, resp) = ui.allocate_exact_size(vec2(112.0, 62.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, p.name));
                    let painter = ui.painter();
                    let r = CornerRadius::same(8);
                    painter.rect_filled(shot, r, s.canvas);
                    // The sidebar, with the logo and three lists.
                    let side = Rect::from_min_max(shot.min, Pos2::new(shot.left() + 30.0, shot.bottom()));
                    painter.rect_filled(side, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, s.sidebar);
                    if s.sidebar == s.canvas {
                        painter.vline(side.right(), side.y_range(), Stroke::new(1.0, s.line));
                    }
                    painter.rect_filled(Rect::from_min_size(side.min + vec2(7.0, 7.0), vec2(9.0, 9.0)), CornerRadius::same(2), p.accent);
                    for n in 0..3 {
                        let y = side.top() + 24.0 + n as f32 * 9.0;
                        let bar = Rect::from_min_size(Pos2::new(side.left() + 7.0, y), vec2(16.0, 3.0));
                        painter.rect_filled(bar, CornerRadius::same(1), s.sidebar_muted.gamma_multiply(0.6));
                    }
                    // A card with a title, a line of text and a button.
                    let card = Rect::from_min_max(Pos2::new(side.right() + 8.0, shot.top() + 9.0), shot.max - vec2(9.0, 9.0));
                    painter.rect_filled(card, CornerRadius::same(5), s.card);
                    painter.rect_stroke(card, CornerRadius::same(5), Stroke::new(1.0, s.line), StrokeKind::Inside);
                    let at = |x: f32, y: f32| card.min + vec2(x, y);
                    painter.rect_filled(Rect::from_min_size(at(7.0, 8.0), vec2(34.0, 4.0)), CornerRadius::same(2), s.ink);
                    painter.rect_filled(Rect::from_min_size(at(7.0, 17.0), vec2(48.0, 3.0)), CornerRadius::same(1), s.muted);
                    painter.rect_filled(Rect::from_min_size(at(7.0, 29.0), vec2(26.0, 8.0)), CornerRadius::same(4), p.accent);
                    let ring = if chosen {
                        Stroke::new(2.0, theme::fg(ui, theme::accent()))
                    } else if theme::pointed(&resp) {
                        Stroke::new(1.0, ui.visuals().widgets.hovered.bg_stroke.color)
                    } else {
                        Stroke::new(1.0, s.line)
                    };
                    painter.rect_stroke(shot, r, ring, StrokeKind::Outside);
                    let name = if chosen { theme::semibold(p.name) } else { RichText::new(p.name).color(theme::muted(ui)) };
                    ui.label(name);
                    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(p.about).clicked()
                })
                .inner;
            if clicked && !chosen {
                theme::set_palette(ui.ctx(), i);
                storage::remember_palette(p.name);
            }
        }
    });
}

fn ui_scale_slider(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let id = egui::Id::unique("ui-scale-dragging");
    let current = ctx.zoom_factor() * 100.0;
    let mut percent = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(current);
    ui.horizontal(|ui| {
        ui.spacing_mut().slider_width = 220.0;
        let (min, max) = storage::UI_SCALE;
        let slider = egui::Slider::new(&mut percent, min * 100.0..=max * 100.0).step_by(5.0).show_value(false);
        let resp = ui.add(slider).on_hover_text("Ctrl + and Ctrl − change it too");
        if resp.dragged() {
            ui.data_mut(|d| d.insert_temp(id, percent));
        } else {
            ui.data_mut(|d| d.remove::<f32>(id));
            if resp.drag_stopped() || resp.changed() {
                ctx.set_zoom_factor(percent / 100.0);
            }
        }
        ui.label(format!("{percent:.0}%"));
        if (current - 100.0).abs() > 0.5 && ui.small_button("Reset").clicked() {
            ctx.set_zoom_factor(1.0);
        }
    });
}

/// Returns true if the module should be removed.
fn module_editor(
    ui: &mut Ui,
    module: &mut Module,
    programmes: &[Programme],
    semester_start: Option<chrono::NaiveDate>,
    breaks: &[Break],
) -> bool {
    let mut remove = false;
    widgets::form_grid(ui, "module-grid", |ui| {
        ui.label("Code");
        ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut module.code));
        ui.end_row();
        ui.label("Name");
        widgets::text_field(ui, &mut module.name, "Module name");
        ui.end_row();
        ui.label("Semester");
        ui.horizontal(|ui| {
            for sem in Semester::ALL {
                ui.selectable_value(&mut module.semester, sem, sem.label());
            }
        });
        ui.end_row();
        ui.label("Applies to");
        ui.horizontal_wrapped(|ui| {
            for p in programmes {
                let mut on = module.applies_to.contains(&p.id);
                if ui
                    .checkbox(&mut on, &p.short)
                    .on_hover_text(&p.name)
                    .changed()
                {
                    if on {
                        module.applies_to.push(p.id.clone());
                    } else {
                        module.applies_to.retain(|id| *id != p.id);
                    }
                }
            }
            ui.separator();
            let mut placement = module.applies_to.iter().any(|id| id == PLACEMENT_MODULE);
            if ui
                .checkbox(&mut placement, "Placement")
                .on_hover_text("The placement module: placement students are checked for being enrolled on it")
                .changed()
            {
                if placement {
                    module.applies_to.push(PLACEMENT_MODULE.into());
                } else {
                    module.applies_to.retain(|id| id != PLACEMENT_MODULE);
                }
            }
        });
        ui.end_row();
    });
    if module.applies_to.iter().any(|id| id == PLACEMENT_MODULE) {
        ui.label(
            RichText::new("Each placement student has “Enrolled on the placement module” to tick, and the dashboard reminds you until it is.")
                .small()
                .color(theme::muted(ui)),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Visits").strong());
        egui::Grid::new("placement-dates-grid")
            .num_columns(3)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                for h in ["", "To be done by", "Mark entered by"] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
                for i in 0..2 {
                    ui.label(format!("Visit {}", i + 1));
                    widgets::opt_date(ui, (module.id, "visit-by", i), &mut module.visit_by[i]);
                    widgets::opt_date(ui, (module.id, "visit-mark-by", i), &mut module.visit_mark_by[i]);
                    ui.end_row();
                }
            });
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "The dashboard reminds you of a visit that isn't booked from {VISIT_REMINDER_DAYS} days before it is to be done, \
                     and of a visit mark not entered as for other marks (Marking deadlines below)."
                ))
                .small()
                .color(theme::muted(ui)),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
        ui.add_space(4.0);
    }

    ui.label(RichText::new("Courseworks").strong());
    if module.courseworks.is_empty() {
        ui.label(RichText::new("None yet.").italics().color(theme::muted(ui)));
    }
    let mut remove_cw = None;
    egui::Grid::new("cw-template-grid")
        .num_columns(7)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            if !module.courseworks.is_empty() {
                for h in ["Title", "Teaching week", "Fixed deadline", "Resolves to", "Marked by", "Weight", ""] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
            }
            for (i, cw) in module.courseworks.iter_mut().enumerate() {
                ui.push_id(cw.id, |ui| {
                    ui.add_sized([200.0, 22.0], egui::TextEdit::singleline(&mut cw.title));
                });
                ui.push_id((cw.id, "week"), |ui| {
                    ui.horizontal(|ui| {
                        let mut has_week = cw.week.is_some();
                        if ui.checkbox(&mut has_week, "").changed() {
                            cw.week = has_week.then_some(1);
                        }
                        if let Some(w) = &mut cw.week {
                            ui.add(egui::DragValue::new(w).range(1..=30).prefix("Week "));
                        }
                    });
                });
                widgets::opt_date(ui, (cw.id, "deadline"), &mut cw.deadline);
                ui.label(widgets::fmt_date(cw.resolve_deadline(semester_start, breaks)));
                egui::ComboBox::from_id_salt((cw.id, "markers"))
                    .selected_text(cw.markers.label())
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for m in Markers::ALL {
                            ui.selectable_value(&mut cw.markers, m, m.label());
                        }
                    })
                    .response
                    .on_hover_text("Who marks it. The second marker's courseworks are the ones shown when you are the second marker.");
                ui.push_id((cw.id, "weight"), |ui| {
                    ui.horizontal(|ui| {
                        let mut has_weight = cw.weight.is_some();
                        if ui.checkbox(&mut has_weight, "").on_hover_text("Share of the module mark").changed() {
                            cw.weight = has_weight.then_some(0);
                        }
                        if let Some(w) = &mut cw.weight {
                            ui.add(egui::DragValue::new(w).range(0..=100).suffix("%"));
                        }
                    });
                });
                if theme::trash_button(ui).on_hover_text("Remove coursework").clicked() {
                    remove_cw = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove_cw {
        module.courseworks.remove(i);
    }
    if !module.courseworks.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new("Marks due").strong());
        egui::Grid::new("cw-marking-grid")
            .num_columns(4)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                for h in ["Coursework", "Working days after the deadline", "Or on a date", "Resolves to"] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
                for cw in &mut module.courseworks {
                    ui.label(&cw.title);
                    ui.push_id((cw.id, "mark-days"), |ui| {
                        ui.horizontal(|ui| {
                            let mut has_days = cw.mark_days.is_some();
                            if ui
                                .checkbox(&mut has_days, "")
                                .on_hover_text("Untick for no marking deadline, unless a date is given")
                                .changed()
                            {
                                cw.mark_days = has_days.then_some(MARKING_WORKING_DAYS);
                            }
                            if let Some(days) = &mut cw.mark_days {
                                ui.add(egui::DragValue::new(days).range(0..=60).suffix(" working days"));
                            }
                        });
                    });
                    widgets::opt_date(ui, (cw.id, "mark-by"), &mut cw.mark_by);
                    let due = cw.resolve_deadline(semester_start, breaks);
                    match (cw.mark_by, cw.mark_days, due) {
                        (Some(by), _, _) => ui.label(widgets::fmt_date(Some(by))),
                        (None, Some(days), Some(due)) => ui.label(widgets::fmt_date(Some(working_days_after(breaks, due, days)))),
                        (None, Some(_), None) => ui.label(RichText::new("once the deadline is set").color(theme::muted(ui))),
                        (None, None, _) => ui.label(RichText::new("not set").color(theme::muted(ui))),
                    };
                    ui.end_row();
                }
            });
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "By the regulations, marks and feedback are due {MARKING_WORKING_DAYS} working days after the deadline. \
                     Weekends and vacations (under Holidays above) don't count, and a deadline on one counts from the next \
                     working day; a week without lectures is a working week. A student's extension moves their marking \
                     deadline on with it."
                ))
                .small()
                .color(theme::muted(ui)),
            )
            .wrap_mode(egui::TextWrapMode::Wrap),
        );
    }
    if let Some(sum) = module.weights_off() {
        ui.colored_label(
            theme::fg(ui, theme::AMBER),
            format!("{} The weights add up to {sum}%, not 100%", icons::WARNING),
        );
    }
    ui.horizontal(|ui| {
        if ui.button(format!("{} Add coursework", icons::PLUS)).clicked() {
            module.courseworks.push(CourseworkTemplate::default());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(RichText::new("Remove module").color(theme::fg(ui, theme::RED)))
                .on_hover_text("Double-click to remove this module")
                .double_clicked()
            {
                remove = true;
            }
        });
    });
    remove
}

/// Courses whose project students are supervised; each list name becomes a
/// sidebar list. Courses with students can't be removed.
fn courses_editor(ui: &mut Ui, programmes: &mut Vec<Programme>, in_use: &HashMap<String, usize>) {
    ui.label(
        RichText::new("Courses sharing a list name are shown together in the sidebar. Add their modules and coursework below.")
            .small()
            .color(theme::muted(ui)),
    );
    let mut remove = None;
    // Course names are long ("SUST (MEC526 + MEC528, CIV521)"): the name
    // takes what the card has to spare.
    let name_width = (ui.available_width() - 380.0).clamp(220.0, 420.0);
    egui::Grid::new("courses-grid")
        .num_columns(5)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for h in ["Name", "Short name", "Sidebar list", "Students", ""] {
                ui.label(RichText::new(h).small().color(theme::muted(ui)));
            }
            ui.end_row();
            for (i, p) in programmes.iter_mut().enumerate() {
                ui.push_id(&p.id, |ui| {
                    ui.add_sized([name_width, 22.0], egui::TextEdit::singleline(&mut p.name));
                });
                ui.push_id((&p.id, "short"), |ui| {
                    ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut p.short));
                });
                ui.push_id((&p.id, "list"), |ui| {
                    ui.add_sized([110.0, 22.0], egui::TextEdit::singleline(&mut p.list));
                });
                let used = in_use.get(&p.id).copied().unwrap_or(0);
                ui.label(used.to_string());
                let button = ui.add_enabled_ui(used == 0, theme::trash_button).inner;
                if button
                    .on_hover_text("Remove course")
                    .on_disabled_hover_text("Students are on this course – move them first")
                    .clicked()
                {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = remove {
        programmes.remove(i);
    }
    if ui.button(format!("{} Add course", icons::PLUS)).clicked() {
        programmes.push(Programme::default());
    }
}

/// Months from enrolment to each stage, per level of an external programme
/// (defaults from Brazilian practice); 0 = doesn't apply.
fn br_rules_editor(ui: &mut Ui, rules: &mut Vec<BrRule>) {
    // A level missing from the file: fill in its defaults.
    for level in BrLevel::ALL {
        if !rules.iter().any(|r| r.level == level) {
            rules.push(BrRule::default_for(level));
        }
    }
    let note = |ui: &mut Ui, text: &str| {
        ui.add(
            egui::Label::new(RichText::new(text).small().color(theme::muted(ui)))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
    };
    note(
        ui,
        "For external students whose programme is followed (“Their programme” in the student's research details): \
         months from enrolment to each stage (0 = doesn't apply), used by “Fill in suggested deadlines”. The defaults \
         are those common in Brazil (CAPES, CNPq); change them to suit other programmes. Each programme sets its own \
         in its regulations, so these are only a starting point.",
    );
    egui::ScrollArea::horizontal().id_salt("br-rules-scroll").show(ui, |ui| {
        egui::Grid::new("br-rules")
            .num_columns(5)
            .striped(true)
            .spacing([14.0, 6.0])
            .show(ui, |ui| {
                for h in ["Level", "Credits", "Proficiency", "Qualifying exam", "Defence"] {
                    ui.label(RichText::new(h).small().color(theme::muted(ui)));
                }
                ui.end_row();
                for level in BrLevel::ALL {
                    let Some(r) = rules.iter_mut().find(|r| r.level == level) else { continue };
                    ui.label(level.label()).on_hover_text(format!("In Brazil: {}", level.portuguese()));
                    for (i, value) in [
                        &mut r.credits_months,
                        &mut r.proficiency_months,
                        &mut r.qualification_months,
                        &mut r.defence_months,
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.push_id((level.label(), i), |ui| {
                            ui.add(egui::DragValue::new(value).range(0..=96).suffix(" months"));
                        });
                    }
                    ui.end_row();
                }
            });
    });
    if ui.small_button("Restore defaults").clicked() {
        *rules = default_br_rules();
    }
    note(
        ui,
        "Brazilian grants: master's up to 24 months and doctorate up to 48 (CAPES Portaria 76/2010, art. 10; CNPq \
         and most FAPs). Extensions: up to 180 days for childbirth, adoption or guardianship (Law 14,925/2024).",
    );
}

//! Small reusable input widgets.

use egui::AsIdSalt;

use chrono::{Datelike, Local, NaiveDate, NaiveTime, Timelike};
use egui::{RichText, Ui};

use crate::model::{Meeting, Platform, Repeat, ReplyStatus, Settings, Span, Timetable, TriState, contact_date_problem, reply_date_problem};
use crate::ui::{icons, theme};

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn fmt_date(date: Option<NaiveDate>) -> String {
    date.map_or_else(|| "—".into(), |d| d.format("%a %d %b %Y").to_string())
}

pub fn fmt_short(date: NaiveDate) -> String {
    date.format("%d %b").to_string()
}

/// The first of the month `date` is in.
fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

/// A date as a button that opens a month calendar. Clicking a day sets the
/// date and closes the calendar; clicking elsewhere or Esc just closes it.
/// Each day is labelled with its full date, for screen readers and tests.
fn date_picker(ui: &mut Ui, date: &mut NaiveDate) -> egui::Response {
    let mut button = ui.button(format!("{} {}", icons::CALENDAR_BLANK, date.format("%a %d %b %Y")));
    let popup_id = button.id.with("calendar");
    // The month on view: the date's own when the calendar opens.
    let month_id = popup_id.with("month");
    let opening = button.clicked() && !egui::Popup::is_id_open(ui.ctx(), popup_id);
    let mut month = ui
        .data(|d| d.get_temp::<NaiveDate>(month_id))
        .filter(|_| !opening)
        .unwrap_or_else(|| first_of_month(*date));
    let mut picked = None;
    egui::Popup::from_toggle_button_response(&button)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let today = today();
            let day_size = egui::vec2(30.0, 24.0);
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.horizontal(|ui| {
                let step = |ui: &mut Ui, text: &str, hover: &str| {
                    ui.add(egui::Button::new(text).frame_when_inactive(false).min_size(egui::vec2(24.0, 24.0)))
                        .on_hover_text(hover)
                        .clicked()
                };
                if step(ui, "«", "Previous year") {
                    month = month.checked_sub_months(chrono::Months::new(12)).unwrap_or(month);
                }
                if step(ui, "‹", "Previous month") {
                    month = month.checked_sub_months(chrono::Months::new(1)).unwrap_or(month);
                }
                // Centred between the arrows, across the width of the week.
                let title = theme::semibold(month.format("%B %Y").to_string());
                let width = 7.0 * day_size.x + 6.0 * 2.0 - 4.0 * (24.0 + 2.0);
                ui.add_sized([width, 24.0], egui::Label::new(title));
                if step(ui, "›", "Next month") {
                    month = month.checked_add_months(chrono::Months::new(1)).unwrap_or(month);
                }
                if step(ui, "»", "Next year") {
                    month = month.checked_add_months(chrono::Months::new(12)).unwrap_or(month);
                }
            });
            let first = month - chrono::Duration::days(i64::from(month.weekday().num_days_from_monday()));
            egui::Grid::new("days").spacing([2.0, 2.0]).show(ui, |ui| {
                for name in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                    ui.add_sized(day_size, egui::Label::new(RichText::new(name).small().color(theme::muted(ui))));
                }
                ui.end_row();
                for week in 0..6 {
                    for weekday in 0..7 {
                        let day = first + chrono::Duration::days(week * 7 + weekday);
                        let mut text = RichText::new(day.day().to_string());
                        if day.month() != month.month() {
                            text = text.color(theme::muted(ui));
                        }
                        let resp = ui.add(egui::Button::new(text).selected(day == *date).frame_when_inactive(day == *date).min_size(day_size));
                        if day == today {
                            let stroke = egui::Stroke::new(1.5, theme::fg(ui, theme::accent()));
                            ui.painter().rect_stroke(resp.rect.shrink(1.0), 6.0, stroke, egui::StrokeKind::Inside);
                        }
                        let label = day.format("%a %d %b %Y").to_string();
                        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
                        if resp.clicked() {
                            picked = Some(day);
                        }
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("Today").clicked() {
                    picked = Some(today);
                }
                if first_of_month(*date) != month && ui.small_button("Back to the date").clicked() {
                    month = first_of_month(*date);
                }
            });
        });
    ui.data_mut(|d| d.insert_temp(month_id, month));
    if let Some(day) = picked {
        egui::Popup::close_id(ui.ctx(), popup_id);
        if day != *date {
            *date = day;
            button.mark_changed();
        }
    }
    button
}

/// An optional date: a "Set date" button when empty, otherwise a picker plus clear button.
pub fn opt_date(ui: &mut Ui, salt: impl AsIdSalt, value: &mut Option<NaiveDate>) {
    ui.push_id(salt, |ui| date_field(ui, value, today()));
}

/// A student's own deadline for a coursework, whose deadline for everyone
/// is `deadline`. A date on that deadline is no extension: it is shown, and
/// kept, as none. "Set date" starts a week after the deadline.
pub fn extension_date(ui: &mut Ui, salt: impl AsIdSalt, value: &mut Option<NaiveDate>, deadline: Option<NaiveDate>) {
    let mut shown = value.filter(|d| Some(*d) != deadline);
    let before = shown;
    let default = deadline.map_or_else(today, |d| d + chrono::Days::new(7));
    ui.push_id(salt, |ui| date_field(ui, &mut shown, default));
    if shown != before {
        *value = shown.filter(|d| Some(*d) != deadline);
    }
}

/// `opt_date`, with "Set date" starting from `default`.
fn date_field(ui: &mut Ui, value: &mut Option<NaiveDate>, default: NaiveDate) {
    ui.horizontal(|ui| match value {
        Some(date) => {
            ui.push_id("date", |ui| date_picker(ui, date));
            if ui.small_button(icons::X).on_hover_text("Clear date").clicked() {
                *value = None;
            }
        }
        None => {
            if ui.button(format!("{} Set date", icons::CALENDAR_BLANK)).clicked() {
                *value = Some(default);
            }
        }
    });
}

/// How long a refused date is explained for, in seconds.
const REFUSED_FOR: f64 = 8.0;

/// A date that must make sense, for the second column of a `form_grid`: a
/// choice `problem` objects to is refused and explained. One already saved
/// that way is kept, with a warning, for the user to correct.
pub fn checked_date(
    ui: &mut Ui,
    salt: impl AsIdSalt,
    value: &mut Option<NaiveDate>,
    default: NaiveDate,
    problem: impl Fn(NaiveDate) -> Option<&'static str>,
) {
    ui.push_id(salt, |ui| {
        ui.vertical(|ui| {
            // A grid's cells have no width limit of their own: see `date_time_cell`.
            ui.set_max_width(270.0);
            let before = *value;
            date_field(ui, value, default);
            let refused_id = ui.scope_id().with("refused");
            let now = ui.input(|i| i.time);
            if *value != before {
                if let Some(why) = value.and_then(&problem) {
                    *value = before;
                    ui.data_mut(|d| d.insert_temp(refused_id, (why, now)));
                } else {
                    ui.data_mut(|d| d.remove::<(&'static str, f64)>(refused_id));
                }
            }
            let refused = ui
                .data(|d| d.get_temp::<(&'static str, f64)>(refused_id))
                .filter(|(_, at)| now - at < REFUSED_FOR);
            let (why, color) = match refused {
                Some((why, at)) => {
                    ui.ctx().request_repaint_after_secs((REFUSED_FOR - (now - at)) as f32);
                    (Some(why), theme::RED)
                }
                None => (value.and_then(&problem), theme::AMBER),
            };
            if let Some(why) = why {
                let text = RichText::new(format!("{} {why}", icons::WARNING)).color(theme::fg(ui, color));
                ui.add(egui::Label::new(text).wrap_mode(egui::TextWrapMode::Wrap));
            }
        });
    });
}

/// The date a student was contacted, for the second column of a `form_grid`.
/// `replied`: when they replied, if they have.
pub fn contact_date(ui: &mut Ui, salt: impl AsIdSalt, value: &mut Option<NaiveDate>, replied: Option<NaiveDate>) {
    let today = today();
    let default = replied.map_or(today, |r| r.min(today));
    checked_date(ui, salt, value, default, |d| contact_date_problem(d, replied, today));
}

/// The date a student replied, for the second column of a `form_grid`.
pub fn reply_date(ui: &mut Ui, salt: impl AsIdSalt, value: &mut Option<NaiveDate>, contacted: Option<NaiveDate>) {
    let today = today();
    checked_date(ui, salt, value, today, |d| reply_date_problem(d, contacted, today));
}

/// An optional time of day, edited as hour/minute drag values.
pub fn opt_time(ui: &mut Ui, salt: impl AsIdSalt, value: &mut Option<NaiveTime>) {
    ui.push_id(salt, |ui| {
        ui.horizontal(|ui| match value {
            Some(time) => {
                let mut h = time.hour();
                let mut m = time.minute();
                ui.add(egui::DragValue::new(&mut h).range(0..=23).custom_formatter(|v, _| format!("{v:02}")));
                ui.label(":");
                ui.add(
                    egui::DragValue::new(&mut m)
                        .range(0..=59)
                        .speed(0.3)
                        .custom_formatter(|v, _| format!("{v:02}")),
                );
                *time = NaiveTime::from_hms_opt(h, m, 0).unwrap_or(*time);
                if ui.small_button(icons::X).on_hover_text("Clear time").clicked() {
                    *value = None;
                }
            }
            None => {
                if ui.button(format!("{} Set time", icons::CLOCK)).clicked() {
                    *value = NaiveTime::from_hms_opt(10, 0, 0);
                }
            }
        });
    });
}

pub fn tri_state(ui: &mut Ui, value: &mut TriState) {
    ui.horizontal(|ui| {
        ui.selectable_value(value, TriState::Unknown, "Unknown");
        ui.selectable_value(value, TriState::Yes, "Yes");
        ui.selectable_value(value, TriState::No, "No");
    });
}

pub fn reply_status(ui: &mut Ui, value: &mut ReplyStatus) {
    ui.horizontal(|ui| {
        for status in [ReplyStatus::Awaiting, ReplyStatus::Replied, ReplyStatus::NoReply] {
            ui.selectable_value(value, status, status.label());
        }
    });
}

pub fn notes(ui: &mut Ui, text: &mut String, hint: &str) {
    ui.add(
        egui::TextEdit::multiline(text)
            .hint_text(hint)
            .desired_rows(3)
            .desired_width(f32::INFINITY),
    );
}

pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str) {
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
}

/// Shows `edit` as a masked field. egui keeps an unmasked undo history of
/// every text field, so for passwords it is wiped after each frame.
pub fn password_field(ui: &mut Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    let mut out = edit.password(true).show(ui);
    out.state.clear_undoer();
    out.state.store(ui.ctx(), out.response.id);
    out.response.response
}

/// A subtle inset frame for a meeting or visit inside a card.
pub fn inner_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(12))
}

/// Date and time of a visit or viva, for the second column of a `form_grid`,
/// with the clash warning. A grid's cells have no width limit of their own, so
/// without one here a long row would stretch the whole panel.
pub fn date_time_cell(
    ui: &mut Ui,
    date: &mut Option<NaiveDate>,
    time: &mut Option<NaiveTime>,
    clash: Option<(&Settings, &Timetable)>,
) {
    ui.vertical(|ui| {
        ui.set_max_width(240.0);
        opt_date(ui, "date", date);
        opt_time(ui, "time", time);
        if let Some((settings, timetable)) = clash {
            clash_alert(ui, settings, timetable, *date, *time);
        }
    });
}

/// What a confirmation asks before something is lost.
#[derive(Clone)]
pub struct Ask {
    pub title: String,
    pub body: String,
    /// The button that goes ahead.
    pub button: String,
}

/// "1 week", "3 weeks".
pub fn plural(n: usize, what: &str) -> String {
    if n == 1 { format!("1 {what}") } else { format!("{n} {what}s") }
}

/// Asks before something is thrown away. `request` is `Some` on the frame
/// it is asked for (a bin clicked); `ask` says what would be lost, or
/// `None` when nothing would be, to go ahead at once. Returns the request
/// once it should happen: straight away, or once confirmed. Call it on
/// every frame the item is drawn, as the question stays open until answered.
pub fn confirmed<T: Clone + Send + Sync + 'static>(
    ui: &Ui,
    id: egui::Id,
    request: Option<T>,
    ask: impl FnOnce(&T) -> Option<Ask>,
) -> Option<T> {
    if let Some(request) = request {
        match ask(&request) {
            None => return Some(request),
            Some(question) => ui.data_mut(|d| {
                d.insert_temp(id, (request, question));
            }),
        }
    }
    let (request, question) = ui.data(|d| d.get_temp::<(T, Ask)>(id))?;
    let mut go = false;
    let mut keep = false;
    let resp = egui::Modal::new(id.with("confirm")).frame(theme::modal_frame(ui)).show(ui.ctx(), |ui| {
        ui.set_width(440.0);
        ui.horizontal(|ui| {
            theme::icon_badge(ui, icons::TRASH, theme::RED, 40.0);
            ui.label(theme::serif(question.title.as_str(), 22.0));
        });
        ui.add_space(4.0);
        ui.add(egui::Label::new(question.body.as_str()).wrap());
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            go = ui.add(theme::danger_button(question.button.as_str())).clicked();
            keep = ui.add(egui::Button::new("Keep").min_size(egui::vec2(0.0, 34.0))).clicked();
        });
    });
    if go || keep || resp.should_close() {
        ui.data_mut(|d| d.remove::<(T, Ask)>(id));
    }
    go.then_some(request)
}

/// "Mon 02 Nov, Mon 09 Nov and 3 more".
fn dates_text(dates: &[NaiveDate]) -> String {
    let shown: Vec<String> = dates.iter().take(3).map(|d| d.format("%a %d %b").to_string()).collect();
    match dates.len() {
        0..=3 => match shown.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
            None => String::new(),
        },
        n => format!("{} and {} more", shown.join(", "), n - 3),
    }
}

/// Asks before a meeting with anything filled in is removed.
fn remove_meeting_ask(m: &Meeting) -> Option<Ask> {
    if m.is_blank() {
        return None;
    }
    let what = match (m.date, &m.repeat) {
        (Some(d), Some(_)) => format!("The meeting repeating from {}", d.format("%a %d %b %Y")),
        (Some(d), None) => format!("The meeting on {}", d.format("%a %d %b %Y")),
        (None, _) => "This meeting".to_string(),
    };
    let mut lost = Vec::new();
    if !m.notes.trim().is_empty() {
        lost.push("its notes".to_string());
    }
    let weeks = m.repeat.as_ref().map_or(0, |r| r.exceptions.len());
    if weeks > 0 {
        lost.push(format!("what was recorded for {}", plural(weeks, "week")));
    }
    let with = if lost.is_empty() { String::new() } else { format!(", with {}", lost.join(" and ")) };
    Some(Ask {
        title: "Remove this meeting?".into(),
        body: format!("{what} is removed from the student's record{with}."),
        button: "Remove".into(),
    })
}

/// Asks before the weeks of a repeating meeting with something recorded go.
fn weeks_lost_ask(lost: &[crate::model::Occurrence], title: &str, button: &str, why: &str) -> Option<Ask> {
    if lost.is_empty() {
        return None;
    }
    let dates: Vec<NaiveDate> = lost.iter().map(|o| o.planned).collect();
    Some(Ask {
        title: title.into(),
        body: format!(
            "{why} {} with something recorded (held, cancelled, moved or with notes) would be lost: {}.",
            plural(lost.len(), "week"),
            dates_text(&dates)
        ),
        button: button.into(),
    })
}

/// When a repeating meeting happens: its first date, interval and end.
fn plan_of(m: &Meeting) -> (Option<NaiveDate>, Option<(u8, Option<NaiveDate>)>) {
    (m.date, m.repeat.as_ref().map(|r| (r.every_weeks, r.until)))
}

/// Two-column form grid with consistent spacing.
pub fn form_grid(ui: &mut Ui, id: impl AsIdSalt, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([12.0, 8.0])
        .min_col_width(130.0)
        .show(ui, add);
}

/// A meeting, visit or viva (by UID) to send to the student.
#[derive(Clone, Debug, PartialEq)]
pub enum Share {
    /// Save an invite file.
    File(String),
    /// Open it in Google Calendar.
    Google(String),
}

/// "Invite file…" and "Google Calendar" buttons for the item `uid`; both
/// need a date to be set.
pub fn share_buttons(ui: &mut Ui, has_date: bool, uid: impl Fn() -> String) -> Option<Share> {
    let mut share = None;
    if ui
        .add_enabled(has_date, egui::Button::new(format!("{} Google Calendar", icons::ARROW_SQUARE_OUT)).small())
        .on_hover_text(
            "Open Google Calendar in the browser with this filled in and the student as a guest. \
             For Google Meet without a link, Google adds one. Check it there and Save to send the invitation.",
        )
        .on_disabled_hover_text("Set a date first")
        .clicked()
    {
        share = Some(Share::Google(uid()));
    }
    if ui
        .add_enabled(has_date, egui::Button::new(format!("{} Invite file…", icons::PAPER_PLANE_TILT)).small())
        .on_hover_text("Save an .ics with the student as attendee, to upload to Outlook and send")
        .on_disabled_hover_text("Set a date first")
        .clicked()
    {
        share = Some(Share::File(uid()));
    }
    share
}

/// "Teaching week 5 · Mon 26 Oct" style label for a date.
pub fn week_label(settings: &Settings, date: NaiveDate) -> String {
    match settings.teaching_week(date) {
        Some((_, week)) => format!("W{week} · {}", date.format("%a %d %b")),
        None => date.format("%a %d %b").to_string(),
    }
}

/// Warns if a meeting on `date` at `time` clashes with the student's
/// timetable; without a time yet, says when they are busy that day, to help
/// choose one. Nothing for a date gone by, when it's too late to matter.
pub fn clash_alert(ui: &mut Ui, settings: &Settings, timetable: &Timetable, date: Option<NaiveDate>, time: Option<NaiveTime>) {
    let Some(date) = date.filter(|d| *d >= today()) else { return };
    match time {
        Some(time) => {
            if let Some(block) = timetable.clash(settings, date, time) {
                clash_warning(ui, format!("Clashes with the student's timetable: busy {} on {}", block.label(), date.format("%a %d %b")));
            }
        }
        None => {
            let busy: Vec<String> = timetable.blocks_on(settings, date).iter().map(|b| b.label()).collect();
            if !busy.is_empty() {
                ui.label(
                    RichText::new(format!("{} The student is busy that day: {}", icons::CLOCK, busy.join(", ")))
                        .small()
                        .color(theme::muted(ui)),
                );
            }
        }
    }
}

fn clash_warning(ui: &mut Ui, text: String) {
    ui.colored_label(theme::fg(ui, theme::AMBER), format!("{} {text}", icons::WARNING));
}

/// `clash_alert` for a meeting: a repeating one is checked in every week still to come.
fn meeting_clash_alert(ui: &mut Ui, m: &Meeting, span: Span, settings: &Settings, timetable: &Timetable) {
    if m.time.is_none() && !m.held {
        clash_alert(ui, settings, timetable, m.date, None);
    }
    let clashes = timetable.meeting_clashes(m, span, settings, today());
    let Some(first) = clashes.first() else { return };
    let when = format!("busy {} on {}", first.block.label(), first.date.format("%a %d %b"));
    clash_warning(ui, match clashes.len() {
        1 => format!("Clashes with the student's timetable: {when}"),
        n => format!("{n} weeks clash with the student's timetable, the first: {when}"),
    });
}

/// Editable list of meetings: date, time, online (Teams / Meet) or room, repetition and
/// notes. `first_label` names the first entry (e.g. "Semester meeting");
/// later entries become follow-ons. Returns the meeting to send, if its
/// invite file or Google Calendar button was clicked.
pub fn meetings_editor(
    ui: &mut Ui,
    salt: impl AsIdSalt,
    meetings: &mut Vec<Meeting>,
    first_label: Option<&str>,
    span: Span,
    settings: &Settings,
    timetable: &Timetable,
) -> Option<Share> {
    let mut invite = None;
    ui.push_id(salt, |ui| {
        let mut remove = None;
        for (i, m) in meetings.iter_mut().enumerate() {
            let title = match (first_label, i) {
                (Some(label), 0) => label.to_string(),
                (Some(_), n) => format!("Follow-on {n}"),
                (None, n) => format!("Meeting {}", n + 1),
            };
            ui.push_id(m.id, |ui| {
                // As it was, to ask before a change of plan loses weeks.
                let before = m.repeat.is_some().then(|| m.clone());
                inner_frame(ui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(theme::semibold(title));
                            if let Some(r) = &m.repeat {
                                theme::chip(ui, every_label(r.every_weeks), theme::accent());
                            } else if m.held {
                                theme::chip(ui, "held", theme::GREEN);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let clicked = theme::trash_button(ui)
                                        .on_hover_text("Remove meeting")
                                        .clicked();
                                    let id = egui::Id::unique(("remove-meeting", m.id));
                                    if confirmed(ui, id, clicked.then_some(()), |_| remove_meeting_ask(m)).is_some() {
                                        remove = Some(i);
                                    }
                                },
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            opt_date(ui, "date", &mut m.date);
                            opt_time(ui, "time", &mut m.time);
                            if m.repeat.is_none() {
                                ui.checkbox(&mut m.held, "Held");
                            }
                            // Here they wrap to a new line when short of room,
                            // rather than run over the title and its chip, or
                            // widen the panel.
                            // Their width is known from the last frame; until
                            // then they wrap, as the panel would keep the width
                            // they widened it to.
                            let width_id = ui.scope_id().with("share-width");
                            let width: f32 = ui.data(|d| d.get_temp(width_id)).unwrap_or(f32::INFINITY);
                            if ui.max_rect().right() - ui.cursor().left() < width {
                                ui.end_row();
                            }
                            let row = ui.horizontal(|ui| {
                                if let Some(share) = share_buttons(ui, m.date.is_some(), || m.uid()) {
                                    invite = Some(share);
                                }
                            });
                            ui.data_mut(|d| d.insert_temp(width_id, row.response.rect.width()));
                        });
                        meeting_clash_alert(ui, m, span, settings, timetable);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut m.online, format!("{} Online", icons::DESKTOP));
                            if m.online {
                                for platform in Platform::ALL {
                                    ui.selectable_value(&mut m.platform, platform, platform.label());
                                }
                            } else {
                                ui.label(RichText::new(icons::MAP_PIN).color(theme::muted(ui)));
                                text_field(ui, &mut m.location, "Room / location");
                            }
                        });
                        if m.online {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(icons::LINK).color(theme::muted(ui)));
                                let hint = match m.platform {
                                    Platform::Teams => "Meeting link (optional; otherwise the one in Settings)",
                                    Platform::GoogleMeet => "https://meet.google.com/…",
                                    Platform::Zoom => "https://…zoom.us/j/…",
                                };
                                text_field(ui, &mut m.link, hint);
                            });
                            if !m.link.trim().is_empty() && !crate::ics::valid_link(&m.link) {
                                ui.colored_label(
                                    theme::fg(ui, theme::AMBER),
                                    format!("{} This doesn't look like a link – it won't go into invitations", icons::WARNING),
                                );
                            }
                        }
                        repeat_editor(ui, m, span, settings, timetable);
                        notes(ui, &mut m.notes, "Meeting notes…");
                    });
                replan(ui, m, before, span, settings);
            });
        }
        if let Some(i) = remove {
            meetings.remove(i);
        }
        let add_label = match (first_label, meetings.is_empty()) {
            (Some(label), true) => format!("{} Add {}", icons::PLUS, label.to_lowercase()),
            (Some(_), false) => format!("{} Add follow-on meeting", icons::PLUS),
            (None, _) => format!("{} Add meeting", icons::PLUS),
        };
        if ui.button(add_label).clicked() {
            meetings.push(Meeting::default());
        }
    });
    invite
}

/// After the first date, interval or end of a repeating meeting changed
/// (from `before`): the change is made at once, unless it would lose weeks
/// with something recorded, which is asked first.
fn replan(ui: &Ui, m: &mut Meeting, before: Option<Meeting>, span: Span, settings: &Settings) {
    let mut request = None;
    if let Some(before) = before
        && plan_of(&before) != plan_of(m)
        && let Some(r) = &mut m.repeat
    {
        let (date, every, until) = (m.date, r.every_weeks, r.until);
        // Put back as it was: `Meeting::replan` makes the change.
        let (old_every, old_until) = before.repeat.as_ref().map_or((every, until), |r| (r.every_weeks, r.until));
        r.every_weeks = old_every;
        r.until = old_until;
        m.date = before.date;
        let mut changed = match date {
            Some(d) if before.date != Some(d) => m.with_start(d),
            _ => m.clone(),
        };
        changed.date = date;
        if let Some(r) = &mut changed.repeat {
            r.every_weeks = every;
            r.until = until;
        }
        request = Some(changed);
    }
    let id = egui::Id::unique(("replan-meeting", m.id));
    let ask = |changed: &Meeting| {
        let lost = m.records_lost(changed, settings, span);
        weeks_lost_ask(&lost, "Change the meeting's weeks?", "Change", "With this change,")
    };
    if let Some(changed) = confirmed(ui, id, request, ask) {
        m.replan(changed, settings, span);
    }
}

fn every_label(weeks: u8) -> String {
    match weeks {
        0 | 1 => format!("{} weekly", icons::REPEAT),
        2 => format!("{} fortnightly", icons::REPEAT),
        n => format!("{} every {n} weeks", icons::REPEAT),
    }
}

/// The "Repeats" controls and, for a repeating meeting, its list of weeks.
fn repeat_editor(ui: &mut Ui, m: &mut Meeting, span: Span, settings: &Settings, timetable: &Timetable) {
    let default_end = m.date.and_then(|d| settings.default_repeat_end(d, span));
    let teaching_end = default_end.as_ref().map(|(end, _)| *end);
    let end_name = default_end.map_or_else(|| "end of teaching".to_string(), |(_, name)| name);
    let mut stop = false;
    ui.horizontal(|ui| {
        let mut on = m.repeat.is_some();
        if ui.checkbox(&mut on, format!("{} Repeats", icons::REPEAT)).changed() {
            if on {
                m.repeat = Some(Repeat::default());
            } else {
                stop = true;
            }
        }
        let Some(r) = &mut m.repeat else { return };
        egui::ComboBox::from_id_salt("every")
            .selected_text(match r.every_weeks {
                0 | 1 => "every week".to_string(),
                n => format!("every {n} weeks"),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut r.every_weeks, 1, "every week");
                for n in 2..=4u8 {
                    ui.selectable_value(&mut r.every_weeks, n, format!("every {n} weeks"));
                }
            });
    });
    let id = egui::Id::unique(("stop-repeating", m.id));
    let ask = |_: &()| {
        let lost = m.records_lost_without_repeat();
        weeks_lost_ask(&lost, "Stop repeating?", "Stop repeating", "Only the first week stays, as a single meeting. The other")
    };
    if confirmed(ui, id, stop.then_some(()), ask).is_some() {
        *m = m.without_repeat();
    }
    let date = m.date;
    if let Some(r) = &mut m.repeat {
        ui.horizontal(|ui| {
            ui.label("until");
            match r.until {
                None => {
                    let text = match teaching_end {
                        Some(end) => format!("{end_name} ({})", fmt_short(end)),
                        None => end_name.clone(),
                    };
                    ui.label(RichText::new(text).strong());
                    if ui
                        .small_button("Change…")
                        .on_hover_text("Stop on another date")
                        .clicked()
                    {
                        r.until = Some(teaching_end.or(date).unwrap_or_else(today));
                    }
                }
                Some(_) => {
                    opt_date(ui, "until", &mut r.until);
                    ui.label(
                        RichText::new(format!("({} = {end_name})", icons::X))
                            .small()
                            .color(theme::muted(ui)),
                    );
                }
            }
        });
    }
    if m.repeat.is_none() {
        return;
    }
    if m.date.is_none() {
        ui.label(
            RichText::new("Set the first date to see the weeks.")
                .small()
                .color(theme::muted(ui)),
        );
        return;
    }
    if m.repeat_end(settings, span).is_none() {
        ui.colored_label(
            theme::fg(ui, theme::AMBER),
            format!("{} Set the semester dates in Settings (or an end date) – only the first week is planned.", icons::WARNING),
        );
    }

    let weeks = m.occurrences(settings, span);
    let clashes = timetable.meeting_clashes(m, span, settings, today());
    let cancelled = weeks.iter().filter(|o| o.cancelled).count();
    let held = weeks.iter().filter(|o| o.held).count();
    let mut header = format!("Weeks ({}", weeks.len());
    if held > 0 {
        header.push_str(&format!(", {held} held"));
    }
    if cancelled > 0 {
        header.push_str(&format!(", {cancelled} cancelled"));
    }
    header.push(')');
    // The week whose notes are open in the notes dialog.
    let notes_open = ui.scope_id().with("notes-open");
    // The week that has had the cursor put in its notes since they opened.
    let notes_focused = notes_open.with("focused");
    let mut open = ui.data(|d| d.get_temp::<NaiveDate>(notes_open));
    let mut changed = Vec::new();
    egui::CollapsingHeader::new(header)
        .id_salt("weeks")
        .show(ui, |ui| {
            egui::Grid::new("weeks-grid")
                .num_columns(5)
                .striped(true)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for h in ["Planned", "Held", "Cancel", "Moved to", "Notes"] {
                        ui.label(RichText::new(h).small().color(theme::muted(ui)));
                    }
                    ui.end_row();
                    for occ in &weeks {
                        let mut edited = occ.clone();
                        let mut planned = RichText::new(week_label(settings, occ.planned));
                        if occ.cancelled {
                            planned = planned.strikethrough().color(theme::muted(ui));
                        }
                        ui.horizontal(|ui| {
                            ui.label(planned);
                            if let Some(clash) = clashes.iter().find(|c| c.planned == occ.planned) {
                                ui.label(RichText::new(icons::WARNING).color(theme::fg(ui, theme::AMBER)))
                                    .on_hover_text(format!("The student is busy {} on {}", clash.block.label(), clash.date.format("%a %d %b")));
                            }
                        });
                        ui.push_id((occ.planned, "held"), |ui| {
                            ui.checkbox(&mut edited.held, "")
                        });
                        ui.push_id((occ.planned, "cancel"), |ui| {
                            ui.checkbox(&mut edited.cancelled, "")
                        });
                        ui.push_id((occ.planned, "move"), |ui| {
                            ui.horizontal(|ui| {
                                if edited.moved_to.is_none() && edited.time.is_none() {
                                    if ui.small_button("Move…").clicked() {
                                        edited.moved_to = Some(occ.planned);
                                        edited.time = m.time;
                                    }
                                } else {
                                    opt_date(ui, "date", &mut edited.moved_to);
                                    opt_time(ui, "time", &mut edited.time);
                                }
                            });
                        });
                        ui.push_id((occ.planned, "notes"), |ui| {
                            if notes_button(ui, &occ.notes).clicked() {
                                open = Some(occ.planned);
                            }
                        });
                        ui.end_row();
                        if edited != *occ {
                            changed.push(edited);
                        }
                    }
                });
        });
    if let Some(planned) = open
        && let Some(i) = weeks.iter().position(|o| o.planned == planned)
    {
        let mut edited = weeks[i].clone();
        match week_notes_dialog(ui, settings, &weeks, i, &mut edited.notes, notes_focused) {
            NotesNav::Stay => {}
            NotesNav::Go(j) => open = Some(weeks[j].planned),
            NotesNav::Close => open = None,
        }
        if edited != weeks[i] {
            changed.push(edited);
        }
    } else {
        open = None;
    }
    ui.data_mut(|d| match open {
        Some(date) => {
            d.insert_temp(notes_open, date);
        }
        None => {
            d.remove::<NaiveDate>(notes_open);
            d.remove::<NaiveDate>(notes_focused);
        }
    });
    for occ in changed {
        m.set_occurrence(occ);
    }
}

/// A week's notes in the weeks list: the start of them, or "Add notes".
/// Opens them in the notes dialog.
fn notes_button(ui: &mut Ui, notes: &str) -> egui::Response {
    let first = notes.lines().map(str::trim).find(|l| !l.is_empty());
    let text = match first {
        Some(line) if notes.trim().lines().count() > 1 => RichText::new(format!("{} {line}…", icons::NOTE)),
        Some(line) => RichText::new(format!("{} {line}", icons::NOTE)),
        None => RichText::new(format!("{} Add notes", icons::NOTE_PENCIL)).color(theme::muted(ui)),
    };
    // A fixed width, cut short with "…", so the column doesn't grow while typing.
    let size = egui::vec2(140.0, ui.spacing().interact_size.y);
    let resp = ui.add_sized(size, egui::Button::new(text).small().truncate().min_size(size));
    match first {
        Some(_) => resp.on_hover_text(notes.trim()),
        None => resp.on_hover_text("Write notes for this week"),
    }
}

enum NotesNav {
    Stay,
    Go(usize),
    Close,
}

/// The notes of week `i` of a repeating meeting, in a dialog over the app
/// (not a window of its own), with buttons to the weeks before and after.
fn week_notes_dialog(
    ui: &mut Ui,
    settings: &Settings,
    weeks: &[crate::model::Occurrence],
    i: usize,
    notes: &mut String,
    focused_week: egui::Id,
) -> NotesNav {
    let occ = &weeks[i];
    let mut nav = NotesNav::Stay;
    let resp = egui::Modal::new(egui::Id::unique("week-notes")).frame(theme::modal_frame(ui)).show(ui.ctx(), |ui| {
        ui.set_width(560.0);
        ui.horizontal(|ui| {
            theme::icon_badge(ui, icons::NOTE_PENCIL, theme::accent(), 40.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(theme::serif("Meeting notes", 22.0));
                let mut when = week_label(settings, occ.planned);
                if occ.moved_to.is_some_and(|d| d != occ.planned) {
                    when.push_str(&format!(" · moved to {}", occ.date().format("%a %d %b")));
                }
                if occ.cancelled {
                    when.push_str(" · cancelled");
                } else if occ.held {
                    when.push_str(" · held");
                }
                ui.label(RichText::new(when).color(theme::muted(ui)));
            });
        });
        ui.add_space(10.0);
        // A new id per week, so the cursor and undo history don't carry over.
        let edit = ui.add(
            egui::TextEdit::multiline(notes)
                .id_salt(("week-notes", occ.planned))
                .hint_text("What was discussed, actions agreed…")
                .desired_rows(14)
                .desired_width(f32::INFINITY),
        );
        // Ready to type on opening, and on moving to another week.
        if ui.data(|d| d.get_temp::<NaiveDate>(focused_week)) != Some(occ.planned) {
            ui.data_mut(|d| d.insert_temp(focused_week, occ.planned));
            edit.request_focus();
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, egui::Button::new(format!("{} Previous week", icons::CARET_LEFT)))
                .clicked()
            {
                nav = NotesNav::Go(i - 1);
            }
            if ui
                .add_enabled(i + 1 < weeks.len(), egui::Button::new(format!("Next week {}", icons::CARET_RIGHT)))
                .clicked()
            {
                nav = NotesNav::Go(i + 1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(theme::primary_button("Done")).clicked() {
                    nav = NotesNav::Close;
                }
            });
        });
    });
    if resp.should_close() {
        nav = NotesNav::Close;
    }
    nav
}

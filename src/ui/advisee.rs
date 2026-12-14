//! Studies advisee section: contact / reply / meetings for each semester.

use egui::Ui;

use crate::model::{AdviseeRecord, ReplyStatus, SemesterContact, Settings, Span, Timetable};
use crate::ui::{theme, widgets};

/// Returns the meeting to send, if asked.
pub fn show(ui: &mut Ui, a: &mut AdviseeRecord, settings: &Settings, timetable: &Timetable) -> Option<widgets::Share> {
    let s1 = semester(ui, "Semester 1", &mut a.s1, settings, timetable);
    ui.add_space(6.0);
    let s2 = semester(ui, "Semester 2", &mut a.s2, settings, timetable);
    s1.or(s2)
}

fn semester(
    ui: &mut Ui,
    title: &str,
    c: &mut SemesterContact,
    settings: &Settings,
    timetable: &Timetable,
) -> Option<widgets::Share> {
    ui.push_id(title, |ui| {
        egui::Frame::group(ui.style())
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::semibold(title).size(15.0));
                widgets::form_grid(ui, "sem-grid", |ui| {
                    ui.label("I contacted them");
                    // A reply date stays stored while the status says otherwise, unseen.
                    let replied = c.replied_on.filter(|_| c.reply == ReplyStatus::Replied);
                    widgets::contact_date(ui, "contacted", &mut c.contacted_on, replied);
                    ui.end_row();

                    ui.label("Their reply");
                    widgets::reply_status(ui, &mut c.reply);
                    ui.end_row();

                    if c.reply == ReplyStatus::Replied {
                        ui.label("Replied on");
                        widgets::reply_date(ui, "replied", &mut c.replied_on, c.contacted_on);
                        ui.end_row();
                    }
                });
                widgets::meetings_editor(
                    ui,
                    "meetings",
                    &mut c.meetings,
                    Some("Semester meeting"),
                    Span::Teaching,
                    settings,
                    timetable,
                )
            })
            .inner
    })
    .inner
}

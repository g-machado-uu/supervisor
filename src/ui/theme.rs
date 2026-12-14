//! Look & feel: the colours of kinds and states, the surfaces of the chosen
//! palette (see `palette`), bundled fonts and icons, and small painted
//! components shared by screens.

use std::sync::Arc;

use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Pos2,
    Rect, Response, RichText, Sense, Shadow, Stroke, TextStyle, Theme, ThemePreference, Ui, Vec2,
    Visuals, WidgetInfo,
};

use crate::model::EventKind;
use crate::ui::icons;
use crate::ui::palette::{self, Surfaces};

// Colours of kinds and states, the same in every palette. Text in them is
// made readable where it's drawn (see `fg`).
/// Muted sage: done, held, submitted; advisees.
pub const GREEN: Color32 = Color32::from_rgb(0x5f, 0x86, 0x64);
/// Soft peach, deepened: waiting on something; placement visits.
pub const AMBER: Color32 = Color32::from_rgb(0xbf, 0x76, 0x45);
/// Deep rosewood: overdue, no reply, destructive.
pub const RED: Color32 = Color32::from_rgb(0x9c, 0x4a, 0x52);
/// Taupe: neutral states; reminders.
pub const GREY: Color32 = Color32::from_rgb(0x8c, 0x7e, 0x71);
/// Dusky mauve, between rosewood and taupe: PhD students.
pub const PLUM: Color32 = Color32::from_rgb(0x7d, 0x5f, 0x84);
/// Old brass, yellower than the peach: my teaching.
pub const BRASS: Color32 = Color32::from_rgb(0x9c, 0x7f, 0x3a);

/// The palette's accent: primary actions, project meetings, links.
pub fn accent() -> Color32 {
    palette::current().accent
}

const SEMIBOLD: &str = "semibold";
const SERIF: &str = "serif";

pub fn apply(ctx: &egui::Context, dark: bool) {
    ctx.set_theme(if dark {
        ThemePreference::Dark
    } else {
        ThemePreference::Light
    });
}

/// Inter for text, DM Serif Display for titles and Phosphor for icons, in
/// front of egui's own fonts (kept as fallbacks for emoji and other scripts).
pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("inter", &include_bytes!("../../assets/fonts/Inter-Regular.ttf")[..]),
        ("inter-semibold", include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")),
        ("dm-serif", include_bytes!("../../assets/fonts/DMSerifDisplay-Regular.ttf")),
        ("phosphor", include_bytes!("../../assets/fonts/Phosphor.ttf")),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let fallbacks = fonts.families[&FontFamily::Proportional].clone();
    // Phosphor maps a–z to blank ligature glyphs, so it must come after a text font.
    let family = |first: &str| {
        let mut keys = vec![first.to_string()];
        if first != "inter" {
            keys.push("inter".into());
        }
        keys.push("phosphor".into());
        keys.extend(fallbacks.iter().cloned());
        keys
    };
    fonts.families.insert(FontFamily::Proportional, family("inter"));
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), family("inter-semibold"));
    fonts.families.insert(FontFamily::Name(SERIF.into()), family("dm-serif"));
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        mono.push("phosphor".into());
    }
    fonts
}

/// One-off style setup at start-up.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        use egui::FontFamily::{Monospace, Proportional};
        style.text_styles = [
            (TextStyle::Heading, FontId::new(28.0, FontFamily::Name(SERIF.into()))),
            (TextStyle::Body, FontId::new(14.0, Proportional)),
            (TextStyle::Monospace, FontId::new(13.0, Monospace)),
            (TextStyle::Button, FontId::new(14.0, Proportional)),
            (TextStyle::Small, FontId::new(12.0, Proportional)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 5.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.window_margin = Margin::same(20);
        style.spacing.menu_margin = Margin::same(8);
    });
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_visuals_of(theme, visuals(theme == Theme::Dark));
    }
}

/// Use the palette numbered `index` in `palette::PALETTES`.
pub fn set_palette(ctx: &egui::Context, index: usize) {
    palette::set(index);
    for theme in [Theme::Light, Theme::Dark] {
        ctx.set_visuals_of(theme, visuals(theme == Theme::Dark));
    }
}

fn visuals(dark: bool) -> Visuals {
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    let s: &Surfaces = palette::surfaces(dark);
    let accent = accent();
    let radius = CornerRadius::same(8);
    v.panel_fill = s.canvas;
    v.window_fill = s.card;
    v.faint_bg_color = s.faint;
    v.extreme_bg_color = if dark { s.canvas } else { s.input };
    v.text_edit_bg_color = Some(s.input);
    v.code_bg_color = s.raised;
    v.window_stroke = Stroke::new(1.0, s.line);
    v.window_corner_radius = CornerRadius::same(16);
    v.menu_corner_radius = CornerRadius::same(10);
    let shadow = Color32::from_black_alpha(if dark { 90 } else { 22 });
    v.window_shadow = Shadow { offset: [0, 8], blur: 28, spread: 0, color: shadow };
    v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: shadow };
    v.warn_fg_color = palette::readable(AMBER, s.card, dark);
    v.error_fg_color = palette::readable(RED, s.card, dark);
    v.hyperlink_color = palette::readable(accent, s.card, dark);
    v.selection.bg_fill = s.selection;
    // Also the colour of selected text, so it is made readable on the selection.
    v.selection.stroke = Stroke::new(1.0, palette::readable(accent, s.selection, dark));
    v.striped = false;
    v.collapsing_header_frame = false;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = s.card;
    w.noninteractive.weak_bg_fill = s.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0, s.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0, s.ink);
    for (state, fill, stroke) in [
        (&mut w.inactive, s.raised, s.line),
        (&mut w.hovered, s.hover, s.hover_line),
        (&mut w.active, s.hover, palette::readable(accent, s.hover, dark)),
        (&mut w.open, s.hover, s.line),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, stroke);
        state.fg_stroke = Stroke::new(1.0, s.ink);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    w.noninteractive.corner_radius = radius;
    v
}

/// A colour of a kind or state as text or an icon: readable on its own
/// wash (`soft`), and so on the cards and canvas too.
pub fn fg(ui: &Ui, c: Color32) -> Color32 {
    let dark = ui.visuals().dark_mode;
    // `soft` is translucent in dark mode: this is it laid on a card.
    let wash = ui.visuals().window_fill.lerp_to_gamma(c, if dark { 0.28 } else { 0.16 });
    palette::readable(c, wash, dark)
}

/// A colour as text on a background of its own, such as a coloured strip.
pub fn fg_on(ui: &Ui, c: Color32, bg: Color32) -> Color32 {
    palette::readable(c, bg, ui.visuals().dark_mode)
}

/// Pointed at, or reached with Tab: painted widgets show both the same
/// way, so the keyboard's place can be seen.
pub fn pointed(resp: &Response) -> bool {
    resp.hovered() || resp.has_focus()
}

/// A soft wash of `c`, for chip and badge backgrounds.
pub fn soft(ui: &Ui, c: Color32) -> Color32 {
    if ui.visuals().dark_mode {
        c.gamma_multiply(0.28)
    } else {
        ui.visuals().window_fill.lerp_to_gamma(c, 0.16)
    }
}

/// The chosen palette's surfaces for the current light or dark mode.
pub fn surfaces(ui: &Ui) -> &'static Surfaces {
    palette::surfaces(ui.visuals().dark_mode)
}

/// Main text colour.
pub fn ink(ui: &Ui) -> Color32 {
    surfaces(ui).ink
}

/// Fades the bottom of a scrolled list into `fill` with a small chevron, so a
/// cut-off list shows that it goes on.
pub fn more_below(ui: &Ui, rect: Rect, fill: Color32) {
    const H: f32 = 28.0;
    let fade = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - H), rect.max);
    let mut mesh = egui::Mesh::default();
    let clear = fill.gamma_multiply(0.0);
    mesh.colored_vertex(fade.left_top(), clear);
    mesh.colored_vertex(fade.right_top(), clear);
    mesh.colored_vertex(fade.left_bottom(), fill);
    mesh.colored_vertex(fade.right_bottom(), fill);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    let painter = ui.painter_at(rect);
    painter.add(mesh);
    painter.text(
        Pos2::new(fade.center().x, fade.bottom() - 7.0),
        Align2::CENTER_CENTER,
        icons::CARET_DOWN,
        FontId::proportional(13.0),
        fg_on(ui, muted(ui), fill),
    );
}

/// Fades the top of a list scrolled down into `fill`, so its first row
/// isn't cut off hard.
pub fn more_above(ui: &Ui, rect: Rect, fill: Color32) {
    const H: f32 = 18.0;
    let fade = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + H));
    let mut mesh = egui::Mesh::default();
    let clear = fill.gamma_multiply(0.0);
    mesh.colored_vertex(fade.left_top(), fill);
    mesh.colored_vertex(fade.right_top(), fill);
    mesh.colored_vertex(fade.left_bottom(), clear);
    mesh.colored_vertex(fade.right_bottom(), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter_at(rect).add(mesh);
}

pub fn sidebar_fill(ui: &Ui) -> Color32 {
    surfaces(ui).sidebar
}

/// Whether the sidebar is the colour of the page, so a line must part them.
pub fn sidebar_is_canvas(ui: &Ui) -> bool {
    let s = surfaces(ui);
    s.sidebar == s.canvas
}

/// Secondary text colour.
pub fn muted(ui: &Ui) -> Color32 {
    surfaces(ui).muted
}

/// Section headings in the sidebar.
pub fn sidebar_muted(ui: &Ui) -> Color32 {
    surfaces(ui).sidebar_muted
}

pub fn semibold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name(SEMIBOLD.into()))
}

pub fn serif(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(FontFamily::Name(SERIF.into())).size(size)
}

pub fn semibold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Icon and colour for each kind of calendar item.
pub fn kind_style(kind: EventKind) -> (&'static str, Color32) {
    match kind {
        EventKind::FypMeeting => (icons::USERS, accent()),
        EventKind::Visit => (icons::BUILDINGS, AMBER),
        EventKind::AdviseeMeeting => (icons::CHAT_CIRCLE_TEXT, GREEN),
        EventKind::PhdMeeting => (icons::GRADUATION_CAP, PLUM),
        EventKind::Deadline => (icons::PUSH_PIN, RED),
        EventKind::Reminder => (icons::BELL, GREY),
        EventKind::Other => (icons::CALENDAR_BLANK, GREY),
        EventKind::Teaching => (icons::CHALKBOARD_TEACHER, BRASS),
    }
}

/// Small rounded pill with a soft coloured background, sized to its text
/// (so it doesn't stretch to fill a table row).
pub fn chip(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    chip_sensing(ui, text.into(), color, Sense::hover())
}

/// A chip that can be clicked, outlined while hovered.
pub fn chip_button(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    chip_sensing(ui, text.into(), color, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn chip_sensing(ui: &mut Ui, text: String, color: Color32, sense: Sense) -> Response {
    let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(12.0), fg(ui, color));
    let size = galley.size() + egui::vec2(16.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let role = if sense.senses_click() { egui::Role::Button } else { egui::Role::Label };
    resp.widget_info(|| WidgetInfo::labeled(role, true, &text));
    ui.painter().rect_filled(rect, CornerRadius::same(10), soft(ui, color));
    if sense.senses_click() && pointed(&resp) {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(10), egui::Stroke::new(1.0, fg(ui, color)), egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg(ui, color));
    resp
}

/// The frame for modal dialogs.
pub fn modal_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::popup(ui.style())
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(24))
}

/// Frame of a card: rounded, light border, on the card fill.
/// Cards lift off the page with one depth strategy: a faint translucent
/// ring and, in light mode, a soft shadow beneath (shadows don't read on
/// dark, so there the ring alone). No solid border to draw the eye.
pub fn card_frame(ui: &Ui) -> egui::Frame {
    let dark = ui.visuals().dark_mode;
    let (ring, shadow) = if dark {
        (Color32::from_white_alpha(16), Shadow::NONE)
    } else {
        (Color32::from_black_alpha(13), Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(12) })
    };
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(Stroke::new(1.0, ring))
        .shadow(shadow)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
}

/// A titled card used to group sections in the detail panel and dashboard.
/// The app version shown in the sidebar, e.g. "v0.3.0".
pub const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame(ui)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                card_title(ui, title);
            }
            add(ui)
        })
        .inner
}

/// Card heading in the small-caps style of the dashboard.
pub fn card_title(ui: &mut Ui, title: &str) {
    ui.label(
        semibold(title.to_uppercase())
            .size(11.5)
            .extra_letter_spacing(0.8)
            .color(muted(ui)),
    );
    ui.add_space(6.0);
}

/// A section of a card under a heading like `card_title`; clicking the
/// heading folds the section away. Returns what `add` returned, if shown.
pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    section_with(ui, title, |_| {}, add)
}

/// A `section` with controls (`right`) at the right of its heading.
pub fn section_with<R>(
    ui: &mut Ui,
    title: &str,
    right: impl FnOnce(&mut Ui),
    add: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(("section", title));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
    let open = state.is_open();
    let caret = if open { icons::CARET_DOWN } else { icons::CARET_RIGHT };
    let heading = semibold(format!("{caret} {}", title.to_uppercase()))
        .size(11.5)
        .extra_letter_spacing(0.8)
        .color(muted(ui));
    ui.horizontal(|ui| {
        if ui
            .add(egui::Label::new(heading).sense(Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(if open { "Fold away" } else { "Show" })
            .clicked()
        {
            state.toggle(ui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(if open { 6.0 } else { 2.0 });
    state.show_body_unindented(ui, add).map(|r| r.inner)
}

/// A card of the details panel that folds: its heading is a caret, an icon
/// and a title in the card's colour, with `right` at the end of the row
/// (shown while open). `open` opens it whatever was left. Returns the card
/// and what `add` returned, if open.
#[allow(clippy::too_many_arguments)]
pub fn fold_card<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    (icon, title, color): (&str, &str, Color32),
    default_open: bool,
    open: bool,
    right: impl FnOnce(&mut Ui),
    add: impl FnOnce(&mut Ui) -> R,
) -> (Response, Option<R>) {
    let out = card_frame(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let id = ui.make_persistent_id(id_salt);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
        if open {
            state.set_open(true);
        }
        let is_open = state.is_open();
        let label = format!("{icon}  {title}");
        let text = fg(ui, color);
        let galley = ui.painter().layout_no_wrap(label.clone(), semibold_font(15.0), text);
        let toggled = ui
            .horizontal(|ui| {
                let size = egui::vec2(20.0 + galley.size().x, galley.size().y.max(24.0));
                let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                resp.widget_info(|| WidgetInfo::selected(egui::Role::DisclosureTriangle, true, is_open, &label));
                let caret = if is_open { icons::CARET_DOWN } else { icons::CARET_RIGHT };
                let hover = pointed(&resp);
                ui.painter().text(
                    Pos2::new(rect.left(), rect.center().y),
                    Align2::LEFT_CENTER,
                    caret,
                    FontId::proportional(12.0),
                    if hover { ink(ui) } else { muted(ui) },
                );
                ui.painter().galley(Pos2::new(rect.left() + 20.0, rect.center().y - galley.size().y / 2.0), galley, text);
                if is_open {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
                }
                resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if is_open { "Fold away" } else { "Show" })
                    .clicked()
            })
            .inner;
        if toggled {
            state.toggle(ui);
        }
        if state.is_open() {
            ui.add_space(6.0);
        }
        state.show_body_unindented(ui, add).map(|r| r.inner)
    });
    (out.response, out.inner)
}

/// A quiet button for removing or deleting: red text, a frame only when
/// pointed at.
pub fn remove_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    let color = fg(ui, RED);
    ui.add(egui::Button::new(RichText::new(text).color(color)).frame_when_inactive(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small bin to remove a row: no frame until pointed at.
pub fn trash_button(ui: &mut Ui) -> Response {
    ui.add(egui::Button::new(RichText::new(icons::TRASH).color(muted(ui))).small().frame_when_inactive(false))
}

/// Serif page title with a muted subtitle, and room for actions on the right.
pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    let heading = |ui: &mut Ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(egui::Label::new(RichText::new(title).heading()).truncate());
            if !subtitle.is_empty() {
                ui.add(egui::Label::new(RichText::new(subtitle).color(muted(ui))).truncate());
            }
        });
    };
    // Beside a wide details panel there may be no room for the title next to
    // the buttons: then the buttons go on a line of their own beneath it.
    // Their width is known from the last frame.
    let buttons_id = ui.scope_id().with(("page-header-buttons", title));
    let buttons: f32 = ui.data(|d| d.get_temp(buttons_id)).unwrap_or(0.0);
    let title_width = ui.fonts_mut(|f| {
        f.layout_no_wrap(title.to_string(), TextStyle::Heading.resolve(ui.style()), Color32::WHITE).size().x
    });
    // Measured as beside the title, with the space after the last button:
    // measured two ways, a width between the two would switch the layout
    // from one frame to the next, and the buttons couldn't be clicked.
    let measure = |ui: &mut Ui, right: Box<dyn FnOnce(&mut Ui) + '_>| {
        let width = ui.horizontal(|ui| right(ui)).response.rect.width() + ui.spacing().item_spacing.x;
        ui.data_mut(|d| d.insert_temp(buttons_id, width));
    };
    if buttons > 0.0 && ui.available_width() < title_width + buttons + 24.0 {
        heading(ui);
        ui.add_space(6.0);
        measure(ui, Box::new(right));
    } else {
        ui.horizontal(|ui| {
            // The buttons first, so a long title is cut short rather than run under them.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let start = ui.cursor().right();
                right(ui);
                let width = start - ui.cursor().right();
                ui.data_mut(|d| d.insert_temp(buttons_id, width));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), heading);
            });
        });
    }
    ui.add_space(14.0);
}

/// The filled powder-blue button used for each screen's main action.
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(semibold(text).color(Color32::WHITE))
        .fill(accent())
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 34.0))
}

/// A button for destructive actions.
pub fn danger_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(semibold(text).color(Color32::WHITE))
        .fill(RED)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .min_size(egui::vec2(0.0, 34.0))
}

/// An icon centred in a softly tinted circle.
pub fn icon_badge(ui: &mut Ui, icon: &str, color: Color32, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size / 2.0, soft(ui, color));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(size * 0.5),
        fg(ui, color),
    );
    resp
}

const AVATAR_COLORS: [Color32; 5] = [
    Color32::from_rgb(0xb5, 0xc9, 0xdc), // powder blue
    Color32::from_rgb(0xf0, 0xc9, 0xae), // soft peach
    Color32::from_rgb(0xc9, 0xbb, 0xab), // taupe
    Color32::from_rgb(0xdd, 0xb3, 0xb3), // dusty rose
    Color32::from_rgb(0xbf, 0xcf, 0xbd), // sage
];

fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter(|w| w.chars().next().is_some_and(char::is_alphabetic));
    let first = words.next().and_then(|w| w.chars().next());
    let last = words.next_back().and_then(|w| w.chars().next());
    first.into_iter().chain(last).flat_map(char::to_uppercase).collect()
}

/// A circle with the person's initials, its colour fixed by the name.
pub fn avatar(ui: &mut Ui, name: &str, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let hash = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let mut fill = AVATAR_COLORS[hash as usize % AVATAR_COLORS.len()];
    if ui.visuals().dark_mode {
        fill = fill.gamma_multiply(0.55);
    }
    let text = initials(name);
    let painter = ui.painter();
    painter.circle_filled(rect.center(), size / 2.0, fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if text.is_empty() { icons::STUDENT.to_string() } else { text },
        semibold_font(size * 0.38),
        ink(ui),
    );
    resp
}

/// A heading of the sidebar's lists; a click folds the section away or
/// opens it again. The caret shows on hover, and while folded.
pub fn nav_section(ui: &mut Ui, name: &str, folded: bool, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    let text = name.to_uppercase();
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, !folded, &text));
    let color = if pointed(&resp) { ink(ui) } else { sidebar_muted(ui) };
    let galley = egui::WidgetText::from(semibold(text).size(10.5).extra_letter_spacing(1.0).color(color)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Body,
    );
    let pos = Pos2::new(rect.left() + 14.0, rect.bottom() - galley.size().y - 3.0);
    let caret_x = pos.x + galley.size().x + 5.0;
    let caret_y = pos.y + galley.size().y / 2.0;
    ui.painter().galley(pos, galley, color);
    if folded || pointed(&resp) {
        let caret = if folded { icons::CARET_RIGHT } else { icons::CARET_DOWN };
        ui.painter().text(Pos2::new(caret_x, caret_y), Align2::LEFT_CENTER, caret, FontId::proportional(10.0), color);
    }
    let hover = if folded { "Show this section" } else { "Fold this section away" };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(hover)
}

/// A sidebar entry: icon, label and an optional count, with the selected one
/// raised as a card-coloured pill.
pub fn nav_item(ui: &mut Ui, icon: &str, label: &str, count: Option<usize>, selected: bool, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, label));
    let dark = ui.visuals().dark_mode;
    let ink = ink(ui);
    let fill = if selected {
        Some(ui.visuals().window_fill)
    } else if pointed(&resp) {
        Some(if dark {
            Color32::from_white_alpha(10)
        } else {
            Color32::from_white_alpha(110)
        })
    } else {
        None
    };
    let painter = ui.painter();
    if let Some(fill) = fill {
        if selected {
            painter.add(
                Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(if dark { 60 } else { 14 }) }
                    .as_shape(rect, CornerRadius::same(10)),
            );
        }
        painter.rect_filled(rect, CornerRadius::same(10), fill);
    }
    let icon_color = if selected { fg(ui, accent()) } else { ink.gamma_multiply(0.8) };
    painter.text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(17.0),
        icon_color,
    );
    let font = if selected { semibold_font(14.0) } else { FontId::proportional(14.0) };
    painter.text(
        Pos2::new(rect.left() + 40.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        ink,
    );
    if let Some(n) = count {
        let text = n.to_string();
        let galley = painter.layout_no_wrap(text, semibold_font(11.5), ink.gamma_multiply(0.75));
        let w = (galley.size().x + 14.0).max(24.0);
        let pill = Rect::from_center_size(
            Pos2::new(rect.right() - 10.0 - w / 2.0, rect.center().y),
            egui::vec2(w, 20.0),
        );
        let pill_fill = if selected {
            soft(ui, accent())
        } else if dark {
            Color32::from_white_alpha(14)
        } else {
            Color32::from_white_alpha(150)
        };
        painter.rect_filled(pill, CornerRadius::same(10), pill_fill);
        painter.galley(pill.center() - galley.size() / 2.0, galley, ink);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row of options in one rounded track, the chosen one raised.
pub fn segmented<T: PartialEq + Clone>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> Response {
    let dark = ui.visuals().dark_mode;
    let track = ui.visuals().widgets.inactive.bg_fill;
    egui::Frame::new()
        .fill(track)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (v, label) in options {
                    let on = *value == *v;
                    let text = if on {
                        semibold(*label)
                    } else {
                        RichText::new(*label).color(muted(ui))
                    };
                    let button = egui::Button::selectable(on, text)
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(egui::vec2(0.0, 28.0));
                    let resp = ui.scope(|ui| {
                        // Keep the raised segment card-coloured rather than selection blue
                        // (the selection stroke also colours the selected text).
                        let raised = if dark { palette::surfaces(true).raised } else { ui.visuals().window_fill };
                        let ink = ui.visuals().text_color();
                        ui.visuals_mut().selection.bg_fill = raised;
                        ui.visuals_mut().selection.stroke = Stroke::new(1.0, ink);
                        ui.add(button)
                    });
                    if resp.inner.clicked() {
                        *value = v.clone();
                    }
                }
            });
        })
        .response
}

/// A filter pill that toggles on and off.
pub fn toggle_pill(ui: &mut Ui, on: &mut bool, icon: &str, label: &str, color: Color32) -> Response {
    let text = RichText::new(format!("{icon}  {label}")).color(if *on { fg(ui, color) } else { muted(ui) });
    let button = egui::Button::new(text)
        .fill(if *on { soft(ui, color) } else { Color32::TRANSPARENT })
        .stroke(if *on {
            Stroke::new(1.0, fg(ui, color).gamma_multiply(0.45))
        } else {
            ui.visuals().widgets.noninteractive.bg_stroke
        })
        .corner_radius(CornerRadius::same(15));
    let resp = ui.add(button);
    if resp.clicked() {
        *on = !*on;
    }
    resp
}

/// A thin rounded progress track.
pub fn progress(ui: &mut Ui, fraction: f32, color: Color32, height: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
    let r = CornerRadius::same((height / 2.0) as u8);
    let painter = ui.painter();
    painter.rect_filled(rect, r, soft(ui, color));
    let mut done = rect;
    done.set_width(rect.width() * fraction.clamp(0.0, 1.0));
    if done.width() > 0.5 {
        painter.rect_filled(done, r, fg(ui, color));
    }
    resp
}

/// A donut chart of `(value, colour)` segments with a label in the middle.
pub fn ring(ui: &mut Ui, size: f32, segments: &[(f32, Color32)], centre: &str, caption: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    let width = size * 0.12;
    let radius = size / 2.0 - width / 2.0;
    let c = rect.center();
    painter.circle_stroke(c, radius, Stroke::new(width, ui.visuals().widgets.inactive.bg_fill));
    let total: f32 = segments.iter().map(|(v, _)| v).sum();
    if total > 0.0 {
        let gap = if segments.iter().filter(|(v, _)| *v > 0.0).count() > 1 { 0.05 } else { 0.0 };
        let mut start = -std::f32::consts::FRAC_PI_2;
        for (value, color) in segments {
            let sweep = value / total * std::f32::consts::TAU;
            if sweep > 0.0 {
                let a0 = start + gap / 2.0;
                let a1 = start + (sweep - gap / 2.0).max(gap / 2.0 + 0.01);
                let steps = ((a1 - a0) / 0.05).ceil().max(2.0) as usize;
                let points = (0..=steps)
                    .map(|i| {
                        let a = a0 + (a1 - a0) * i as f32 / steps as f32;
                        c + radius * egui::vec2(a.cos(), a.sin())
                    })
                    .collect();
                painter.line(points, Stroke::new(width, fg(ui, *color)));
            }
            start += sweep;
        }
    }
    let ink = ui.visuals().text_color();
    painter.text(c - egui::vec2(0.0, 7.0), Align2::CENTER_CENTER, centre, semibold_font(size * 0.2), ink);
    painter.text(
        c + egui::vec2(0.0, size * 0.13),
        Align2::CENTER_CENTER,
        caption,
        FontId::proportional(11.0),
        muted(ui),
    );
    resp
}

/// The eye that shows or hides private details; like the Reveal and Hide
/// buttons, its icon is what a click does. Returns true when clicked.
/// `what` is what it shows, for the hover text.
pub fn eye_button(ui: &mut Ui, shown: bool, what: &str) -> bool {
    let (icon, hover) = if shown {
        (icons::EYE_SLASH, format!("Hide {what}"))
    } else {
        (icons::EYE, format!("Reveal {what}"))
    };
    let resp = ui.add(egui::Button::new(RichText::new(icon).size(17.0).color(muted(ui))).frame(false));
    // Named by what it does, for screen readers and tests.
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &hover));
    resp.on_hover_text(hover).clicked()
}

#[cfg(test)]
mod tests {
    /// Every non-ASCII character shown in the UI must exist in the bundled
    /// fonts, otherwise it renders as an empty box on some systems.
    #[test]
    fn ui_glyphs_are_available() {
        let sources = [
            include_str!("../app.rs"),
            include_str!("advisee.rs"),
            include_str!("calendar.rs"),
            include_str!("dashboard.rs"),
            include_str!("fyp.rs"),
            include_str!("lock.rs"),
            include_str!("placement.rs"),
            include_str!("settings.rs"),
            include_str!("student_form.rs"),
            include_str!("student_list.rs"),
            include_str!("theme.rs"),
            include_str!("timetable.rs"),
            include_str!("widgets.rs"),
        ];
        let ctx = egui::Context::default();
        ctx.set_fonts(super::fonts());
        let mut out = ctx.run_ui(Default::default(), |_| {});
        out.textures_delta.clear();
        for family in [
            egui::FontFamily::Proportional,
            egui::FontFamily::Name(super::SEMIBOLD.into()),
            egui::FontFamily::Name(super::SERIF.into()),
        ] {
            let font = egui::FontId::new(14.0, family);
            let mut missing: Vec<char> = sources
                .iter()
                .flat_map(|src| src.lines())
                .filter(|line| !line.trim_start().starts_with("//"))
                .flat_map(str::chars)
                .chain(super::icons::ALL.iter().flat_map(|i| i.chars()))
                .filter(|c| !c.is_ascii() && !ctx.fonts_mut(|f| f.has_glyph(&font, *c)))
                .collect();
            missing.dedup();
            assert!(missing.is_empty(), "missing glyphs in {:?}: {missing:?}", font.family);
        }
    }

    /// The text fonts must not have glyphs at the icon codepoints, or they
    /// would be drawn instead of the Phosphor icons (Inter ships some in the
    /// Private Use Area; the bundled copies are subset without them).
    #[test]
    fn text_fonts_leave_icons_to_phosphor() {
        let all = super::fonts();
        for text_font in ["inter", "inter-semibold", "dm-serif"] {
            let mut fonts = egui::FontDefinitions::empty();
            fonts.font_data.insert(text_font.into(), all.font_data[text_font].clone());
            fonts.families.insert(egui::FontFamily::Proportional, vec![text_font.into()]);
            let ctx = egui::Context::default();
            ctx.set_fonts(fonts);
            let mut out = ctx.run_ui(Default::default(), |_| {});
            out.textures_delta.clear();
            let font = egui::FontId::proportional(14.0);
            let shadowed: Vec<_> = super::icons::ALL
                .iter()
                .flat_map(|i| i.chars())
                .filter(|c| ctx.fonts_mut(|f| f.has_glyph(&font, *c)))
                .collect();
            assert!(shadowed.is_empty(), "{text_font} has glyphs for icons {shadowed:?}");
        }
    }

    #[test]
    fn initials_of_names() {
        assert_eq!(super::initials("Aisha Khan"), "AK");
        assert_eq!(super::initials("Sean O'Neill"), "SO");
        assert_eq!(super::initials("Li"), "L");
        assert_eq!(super::initials(""), "");
    }
}

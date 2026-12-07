// Hive Planner: the app window. You enter how many of each bee you own on the
// left, and the right side shows the symmetrical hive you can edit and save.

// Don't open a black console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod data;
mod render;
mod settings;

use data::{catalog, rarity_of, Catalog, Cell, Fill, Grid, MiddleCol, Order, Pin, Rarity, Swap, CAPACITY, COLS, EMPTY, ROWS};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontFamily, FontId, Key, Pos2, Rect, Rounding,
    Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use settings::{Hive, MAX_HIVES};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Colours, sizes and fonts
// ---------------------------------------------------------------------------

/// The colours used by the interface.
struct Pal {
    bg: Color32,
    panel: Color32,
    card: Color32,
    raised: Color32,
    border: Color32,
    border_hi: Color32,
    text: Color32,
    muted: Color32,
    faint: Color32,
    accent: Color32,
    accent_hi: Color32,
    on_accent: Color32,
    warn: Color32,
}

// A line style: thickness and colour.
fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke::new(width, color)
}

// Turns a hex number like 0x2f6bff into a colour.
fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// The dark theme: navy backgrounds with one blue accent colour.
fn pal() -> Pal {
    Pal {
        bg: hex(0x0b0f19), panel: hex(0x111726), card: hex(0x161d2e), raised: hex(0x1d2539),
        border: hex(0x232c41), border_hi: hex(0x323d57), text: hex(0xe9edf5),
        muted: hex(0x8089a0), faint: hex(0x4b546a), accent: hex(0x2f6bff),
        accent_hi: hex(0x4a80ff), on_accent: hex(0xffffff), warn: hex(0xff7a7a),
    }
}

// Bee card size and spacing; 6 cards per row.
const CARD_W: f32 = 108.0;
const CARD_H: f32 = 142.0;
const CARD_GAP: f32 = 10.0;
const PER_ROW: usize = 6;
// Width of one full row of cards.
const GRID_W: f32 = PER_ROW as f32 * (CARD_W + CARD_GAP) - CARD_GAP;
/// A little extra room around the cards so their borders don't get cut off
/// at the edge of the scrolling area.
const GRID_PAD: f32 = 4.0;
// Size of the bee picture on a card, and of the + / − buttons.
const ICON: f32 = 64.0;
const BTN: f32 = 26.0;
// The filter tabs above the cards.
const FILTERS: [&str; 8] = ["All", "Owned", "Special", "Exotic", "Mythic", "Legendary", "Epic", "Rare"];

// Shortcuts for the three Poppins font weights.
fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// The bee groups in the order the card list shows them: rarest first,
/// since those are the ones that matter most for a hive.
fn sections() -> impl Iterator<Item = &'static (Rarity, Vec<String>)> {
    catalog().groups.iter().rev()
}

/// Cuts a long name down to `max` letters and adds "…".
fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_string()
    } else {
        format!("{}…", name.chars().take(max - 1).collect::<String>())
    }
}

// ---------------------------------------------------------------------------
// What the app keeps track of
// ---------------------------------------------------------------------------

/// A + or − button being held down, so the count keeps going up or down.
struct Hold {
    bee: String,
    step: i64,   // +1 or -1
    next: f64,   // when the next step happens
    active: bool, // false once the count can't change any more
}

/// A small text box being typed in: a bee count or a hive name.
struct Edit {
    key: String,
    text: String,
    focused: bool,
}

/// What the preview picture was last drawn for. If any of this changes,
/// the picture is drawn again.
#[derive(Clone, Copy, PartialEq)]
struct PreviewKey {
    width: u32,
    height: u32,
    icons: bool,
    version: u64,
}

/// Something the user did on the hive tabs, handled after the tabs are drawn.
enum TabAction {
    Switch(usize),
    Add,
    Rename(usize),
    Duplicate(usize),
    AskDelete(usize),
}

/// Everything the app knows while it's running.
struct App {
    settings: settings::Settings,
    filter: usize, // which filter tab is selected
    scroll_to_top: bool,
    textures: HashMap<String, TextureHandle>, // bee pictures loaded for the cards
    /// The current hive with your swaps and pins applied
    /// (None when nothing's entered yet or the counts don't work).
    grid: Option<Grid>,
    /// Messages about pins that can't be placed with the current counts.
    edit_notes: Vec<String>,
    version: u64, // goes up on every change, so the preview knows to redraw
    /// The preview picture, drawn at its exact on-screen size, and what it was drawn for.
    preview: Option<(TextureHandle, PreviewKey)>,
    error: Option<String>, // why the hive can't be built, if it can't
    dirty: bool,           // something changed: rebuild the hive and save
    hold: Option<Hold>,
    count_edit: Option<Edit>,          // a bee count being typed
    rename: Option<(usize, Edit)>,     // a hive tab being renamed
    confirm_delete: Option<usize>,     // hive waiting for "Delete?" confirmation
    /// The first cell you clicked for a swap.
    selected: Option<Cell>,
    flash: Option<(String, f64)>, // a short message and when it disappears
    clipboard: Option<arboard::Clipboard>,
    now: f64, // current time, in seconds since the app started
}

impl App {
    /// Sets up fonts and the look, and loads your saved hives.
    fn new(cc: &eframe::CreationContext<'_>, startup_note: Option<String>) -> Self {
        // Use Poppins everywhere, keeping egui's own fonts as a backup for
        // symbols Poppins doesn't have.
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert("poppins".into(), egui::FontData::from_static(assets::FONT_REGULAR));
        fonts.font_data.insert("poppins_medium".into(), egui::FontData::from_static(assets::FONT_MEDIUM));
        fonts.font_data.insert("poppins_bold".into(), egui::FontData::from_static(assets::FONT_BOLD));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "poppins".into());
        let fallback: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
        let mut med = vec!["poppins_medium".to_string()];
        med.extend(fallback.iter().cloned());
        let mut bld = vec!["poppins_bold".to_string()];
        bld.extend(fallback.iter().cloned());
        fonts.families.insert(FontFamily::Name("medium".into()), med);
        fonts.families.insert(FontFamily::Name("bold".into()), bld);
        cc.egui_ctx.set_fonts(fonts);
        apply_style(&cc.egui_ctx);

        Self {
            settings: settings::load(),
            filter: 0,
            scroll_to_top: false,
            textures: HashMap::new(),
            grid: None,
            edit_notes: Vec::new(),
            version: 0,
            preview: None,
            error: None,
            dirty: true,
            hold: None,
            count_edit: None,
            rename: None,
            confirm_delete: None,
            selected: None,
            flash: startup_note.map(|n| (n, 10.0)), // e.g. a problem with bees.json, shown for 10 seconds
            clipboard: None,
            now: 0.0,
        }
    }

    fn pal(&self) -> Pal {
        pal()
    }

    /// The hive in the open tab.
    fn hive(&self) -> &Hive {
        &self.settings.hives[self.settings.current]
    }

    fn hive_mut(&mut self) -> &mut Hive {
        &mut self.settings.hives[self.settings.current]
    }

    /// How many of this bee you have in the open hive.
    fn count(&self, bee: &str) -> u32 {
        self.hive().counts.get(bee).copied().unwrap_or(0)
    }

    /// Total bees in the open hive.
    fn total(&self) -> i64 {
        self.hive().counts.values().map(|v| *v as i64).sum()
    }

    /// Slots still free (out of 55).
    fn free(&self) -> i64 {
        CAPACITY as i64 - self.total()
    }

    /// Shows a short message at the bottom for a few seconds.
    fn flash(&mut self, text: impl Into<String>) {
        self.flash = Some((text.into(), self.now + 3.5));
    }

    /// Changes a bee's count, but never lets the total go over 55.
    /// Returns true if the count actually changed.
    fn set_count(&mut self, bee: &str, n: i64) -> bool {
        let cur = self.count(bee) as i64;
        let mut n = n.clamp(0, 999);
        let mut capped = false;
        // only as many as there's room for
        if n > cur {
            let room = cur + self.free().max(0);
            if n > room {
                n = room;
                capped = true;
            }
        }
        if n == cur {
            if capped {
                self.flash(format!("The hive is full ({CAPACITY} / {CAPACITY}). Remove a bee to add another."));
            }
            return false;
        }
        if n == 0 {
            self.hive_mut().counts.remove(bee);
        } else {
            self.hive_mut().counts.insert(bee.to_string(), n as u32);
        }
        self.dirty = true;
        if capped {
            self.flash(format!("Only room for {n} {bee}: the hive has {CAPACITY} slots."));
        }
        true
    }

    /// The bee's picture for its card, sized for the screen so it stays sharp.
    /// Loaded once and then reused.
    fn bee_texture(&mut self, ctx: &egui::Context, bee: &str) -> Option<egui::TextureId> {
        let px = (ICON * ctx.pixels_per_point()).round() as u32;
        let key = format!("{bee}@{px}");
        if !self.textures.contains_key(&key) {
            let img = assets::bee_image(bee)?;
            let img = image::imageops::resize(&img, px, px, image::imageops::FilterType::Lanczos3);
            let ci = egui::ColorImage::from_rgba_unmultiplied([px as usize, px as usize], img.as_raw());
            self.textures.insert(key.clone(), ctx.load_texture(&key, ci, TextureOptions::LINEAR));
        }
        self.textures.get(&key).map(|t| t.id())
    }

    /// After a change: saves everything, then rebuilds the hive and applies
    /// your swaps and pins. Does nothing if nothing changed.
    fn refresh_layout(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.version += 1;
        settings::save(&self.settings);
        self.error = None;
        self.grid = None;
        self.edit_notes.clear();
        if self.total() == 0 {
            return; // no bees yet: show an empty preview, not an error
        }
        let hive = self.hive();
        match data::plan_hive(&hive.counts, hive.layout) {
            Ok(mut grid) => {
                self.edit_notes = data::apply_edits(&mut grid, &hive.swaps, &hive.pins);
                self.grid = Some(grid);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// The message under the cards. A recent flash message comes first, then
    /// errors (in red), then a tip that depends on how full the hive is.
    fn status(&self) -> (String, Color32) {
        let p = self.pal();
        if let Some((text, until)) = &self.flash {
            if self.now < *until {
                return (text.clone(), p.muted);
            }
        }
        if let Some(e) = &self.error {
            return (e.clone(), p.warn);
        }
        if let Some(n) = self.edit_notes.first() {
            return (n.clone(), p.warn);
        }
        let free = self.free();
        let text = if free == CAPACITY as i64 {
            "Add your bees with + or click a number to type it."
        } else if free <= 0 {
            "The hive is full. Lower a bee to make room for another."
        } else {
            "Click a number to type it, or hold + / − to count fast."
        };
        (text.into(), p.muted)
    }

    /// Draws the hive at full size for saving or copying.
    fn full_size_picture(&mut self) -> Option<image::RgbaImage> {
        match &self.grid {
            Some(grid) => Some(render::render(grid, self.settings.hive_icons, render::SAVE_SCALE)),
            None => {
                self.flash("Nothing to save yet: fix the counts first.");
                None
            }
        }
    }

    /// "Save PNG": asks where to save, using the hive's name as the file name.
    fn save_png(&mut self) {
        let Some(img) = self.full_size_picture() else { return };
        let file = rfd::FileDialog::new()
            .set_file_name(format!("{}.png", self.hive().name))
            .add_filter("PNG image", &["png"])
            .save_file();
        if let Some(mut path) = file {
            if path.extension().is_none() {
                path.set_extension("png");
            }
            let msg = match img.save(&path) {
                Ok(()) => format!("Saved {}", path.file_name().unwrap_or_default().to_string_lossy()),
                Err(e) => format!("Couldn't save the PNG: {e}"),
            };
            self.flash(msg);
        }
    }

    /// "Copy": puts the hive picture on the clipboard.
    fn copy_picture(&mut self) {
        let Some(img) = self.full_size_picture() else { return };
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let result = match self.clipboard.as_mut() {
            Some(cb) => cb
                .set_image(arboard::ImageData {
                    width: img.width() as usize,
                    height: img.height() as usize,
                    bytes: std::borrow::Cow::Owned(img.into_raw()),
                })
                .map_err(|e| e.to_string()),
            None => Err("the clipboard isn't available".into()),
        };
        match result {
            Ok(()) => self.flash("Picture copied. Paste it anywhere with Ctrl+V."),
            Err(e) => self.flash(format!("Couldn't copy the picture: {e}")),
        }
    }

    /// "Clear all": sets every bee in the open hive back to 0.
    fn clear_all(&mut self) {
        self.hive_mut().counts.clear();
        self.hold = None;
        self.count_edit = None;
        self.dirty = true;
    }

    /// Is any of these cells held by a pin?
    fn pinned(&self, positions: &[(usize, usize)]) -> bool {
        self.hive().pins.iter().any(|p| p.cell.covers(p.mirrored).iter().any(|xy| positions.contains(xy)))
    }

    /// Opens another hive tab and resets anything half-done in the old one.
    fn switch_hive(&mut self, i: usize) {
        self.settings.current = i;
        self.selected = None;
        self.count_edit = None;
        self.hold = None;
        self.scroll_to_top = true;
        self.dirty = true;
    }

    /// A hive name that isn't taken yet: "Hive 2", then "Hive 2 2", and so on.
    fn unique_name(&self, base: &str) -> String {
        let taken = |n: &str| self.settings.hives.iter().any(|h| h.name == n);
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap()
    }
}

/// Colours and spacing for egui's own built-in pieces we use (scrollbar,
/// text boxes, right-click menu), so they match the rest of the app.
fn apply_style(ctx: &egui::Context) {
    let p = pal();
    let mut v = egui::Visuals::dark();
    v.panel_fill = p.bg;
    v.window_fill = p.raised;
    v.window_stroke = stroke(1.0, p.border_hi);
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(10.0);
    v.extreme_bg_color = p.raised;
    v.selection.bg_fill = p.accent;
    v.selection.stroke = stroke(1.0, p.on_accent);
    v.text_cursor.stroke = stroke(1.5, p.text);
    // scrollbar and menu item colours (normal, hovered, pressed)
    v.widgets.inactive.bg_fill = p.border_hi;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.fg_stroke.color = p.text;
    v.widgets.hovered.bg_fill = p.faint;
    v.widgets.hovered.weak_bg_fill = p.border_hi;
    v.widgets.hovered.fg_stroke.color = p.text;
    v.widgets.active.bg_fill = p.muted;
    v.widgets.active.weak_bg_fill = p.border_hi;
    v.widgets.active.fg_stroke.color = p.text;
    v.widgets.noninteractive.fg_stroke.color = p.muted;
    ctx.set_visuals(v);
    // a thin scrollbar that always takes its own space, and tighter spacing
    ctx.style_mut(|s| {
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = false;
        s.spacing.item_spacing = Vec2::ZERO;
        s.spacing.button_padding = vec2(12.0, 6.0);
        s.spacing.menu_margin = egui::Margin::same(6.0);
        s.text_styles.insert(egui::TextStyle::Button, medium(13.0));
    });
}

// ---------------------------------------------------------------------------
// Small drawing helpers
// ---------------------------------------------------------------------------

// How wide a piece of text is in this font.
fn text_width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.fonts(|f| f.layout_no_wrap(text.to_string(), font, Color32::WHITE).size().x)
}

// Draws a + or − sign with lines, so it looks the same with any font.
fn plus_minus(painter: &egui::Painter, center: Pos2, plus: bool, color: Color32) {
    let s = 4.5;
    let st = stroke(1.8, color);
    painter.line_segment([center - vec2(s, 0.0), center + vec2(s, 0.0)], st);
    if plus {
        painter.line_segment([center - vec2(0.0, s), center + vec2(0.0, s)], st);
    }
}

// Button styles: outlined, solid blue, and solid red.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Ghost,
    Accent,
    Danger,
}

/// Draws a rounded button and returns true when it's clicked.
fn button(ui: &mut Ui, p: &Pal, rect: Rect, text: &str, kind: Kind, id: &str) -> bool {
    let resp = ui.interact(rect, ui.id().with(id), Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let painter = ui.painter();
    match kind {
        Kind::Accent => {
            painter.rect_filled(rect, Rounding::same(10.0), if hot { p.accent_hi } else { p.accent });
            painter.text(rect.center(), Align2::CENTER_CENTER, text, medium(13.0), p.on_accent);
        }
        Kind::Danger => {
            let fill = if hot { hex(0xe5484d) } else { hex(0xc8373c) };
            painter.rect_filled(rect, Rounding::same(10.0), fill);
            painter.text(rect.center(), Align2::CENTER_CENTER, text, medium(13.0), p.on_accent);
        }
        Kind::Ghost => {
            painter.rect(rect, Rounding::same(10.0), if hot { p.raised } else { p.panel }, stroke(1.0, p.border_hi));
            painter.text(rect.center(), Align2::CENTER_CENTER, text, medium(13.0), p.text);
        }
    }
    resp.clicked()
}

// How wide a button with this text needs to be.
fn button_width(ui: &Ui, text: &str) -> f32 {
    text_width(ui, text, medium(13.0)) + 36.0
}

// How wide a row of tab-style options needs to be.
fn segmented_width(ui: &Ui, options: &[&str]) -> f32 {
    options.iter().map(|o| text_width(ui, o, medium(13.0)) + 26.0).sum::<f32>() + 8.0
}

/// A row of options where one is selected (like "Names | Pictures").
/// Returns the option that was clicked, if any.
fn segmented(ui: &mut Ui, p: &Pal, origin: Pos2, options: &[&str], selected: usize, h: f32, id: &str) -> Option<usize> {
    let total = segmented_width(ui, options);
    let painter = ui.painter().clone();
    painter.rect(Rect::from_min_size(origin, vec2(total, h + 8.0)), Rounding::same(12.0), p.card, stroke(1.0, p.border));
    let mut x = origin.x + 4.0;
    let mut clicked = None;
    for (i, opt) in options.iter().enumerate() {
        let w = text_width(ui, opt, medium(13.0)) + 26.0;
        let r = Rect::from_min_size(pos2(x, origin.y + 4.0), vec2(w, h));
        let resp = ui.interact(r, ui.id().with((id, i)), Sense::click());
        let sel = i == selected;
        // the selected option gets a raised background
        if sel {
            painter.rect(r, Rounding::same(9.0), p.raised, stroke(1.0, p.border_hi));
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let fg = if sel || resp.hovered() { p.text } else { p.muted };
        painter.text(r.center(), Align2::CENTER_CENTER, *opt, medium(13.0), fg);
        if resp.clicked() && !sel {
            clicked = Some(i);
        }
        x += w;
    }
    clicked
}

/// A label on the left and its options on the right
/// (used for "Rarest bees", "Fill" and the other settings above the preview).
fn option_row(ui: &mut Ui, p: &Pal, inner: Rect, y: f32, label: &str, options: &[&str], selected: usize, id: &str) -> Option<usize> {
    ui.painter().text(pos2(inner.left(), y + 19.0), Align2::LEFT_CENTER, label, regular(13.0), p.muted);
    let w = segmented_width(ui, options);
    segmented(ui, p, pos2(inner.right() - w, y), options, selected, 30.0, id)
}

/// A small one-line text box for typing a bee count or a hive name.
/// Returns None while you're still typing, Some(Some(text)) when you press
/// Enter or click away, and Some(None) if you press Escape to cancel.
fn text_box(ui: &mut Ui, p: &Pal, rect: Rect, edit: &mut Edit, font: FontId, center: bool) -> Option<Option<String>> {
    ui.painter().rect(rect, Rounding::same(8.0), p.raised, stroke(1.0, p.accent));
    let id = ui.id().with(("edit", edit.key.clone()));
    let te = egui::TextEdit::singleline(&mut edit.text)
        .id(id)
        .font(font)
        .horizontal_align(if center { egui::Align::Center } else { egui::Align::Min })
        .vertical_align(egui::Align::Center)
        .frame(false)
        .text_color(p.text)
        .margin(Vec2::ZERO)
        .desired_width(rect.width() - 12.0);
    let resp = ui.put(rect.shrink2(vec2(6.0, 2.0)), te);
    // When the box first opens: put the cursor in it and select all the
    // text, so typing replaces it.
    if !edit.focused {
        edit.focused = true;
        resp.request_focus();
        if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), id) {
            let n = edit.text.chars().count();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(n),
            )));
            st.store(ui.ctx(), id);
        }
        return None;
    }
    let (enter, esc) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if esc {
        Some(None)
    } else if enter || resp.lost_focus() {
        Some(Some(edit.text.trim().to_string()))
    } else {
        None
    }
}

/// The six corners of a hexagon around `center`.
fn hex_points(center: Pos2, r: f32) -> Vec<Pos2> {
    (0..6)
        .map(|k| {
            let a = std::f32::consts::PI / 3.0 * k as f32;
            pos2(center.x + r * a.cos(), center.y + r * a.sin())
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

impl App {
    /// The hive tabs at the top left, with a + button to add one.
    /// Double-click a tab to rename it; right-click for more options.
    fn hive_tabs(&mut self, ui: &mut Ui, inner: Rect) {
        let p = self.pal();
        let painter = ui.painter().clone();
        let (y0, h) = (inner.top(), 36.0);
        painter.line_segment([pos2(inner.left(), y0 + h), pos2(inner.right(), y0 + h)], stroke(1.0, p.border));
        let count = self.settings.hives.len();
        let mut x = inner.left();
        let mut action = None;
        for i in 0..count {
            let label = short(&self.settings.hives[i].name, 18);
            let renaming = self.rename.as_ref().is_some_and(|(j, _)| *j == i);
            let w = if renaming { 170.0 } else { text_width(ui, &label, medium(13.0)) + 28.0 };
            let r = Rect::from_min_size(pos2(x, y0), vec2(w, h));
            if renaming {
                // this tab is a text box while you rename it
                let (_, edit) = self.rename.as_mut().unwrap();
                if let Some(result) = text_box(ui, &p, r.shrink2(vec2(4.0, 4.0)), edit, medium(13.0), false) {
                    if let Some(name) = result.filter(|n| !n.is_empty()) {
                        self.settings.hives[i].name = short(&name, 24).trim_end_matches('…').to_string();
                        self.dirty = true;
                    }
                    self.rename = None;
                }
            } else {
                // a normal tab: the open one is underlined in blue
                let resp = ui.interact(r, ui.id().with(("hive", i)), Sense::click());
                let active = i == self.settings.current;
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                let fg = if active || resp.hovered() { p.text } else { p.muted };
                painter.text(r.center() - vec2(0.0, 1.0), Align2::CENTER_CENTER, &label, medium(13.0), fg);
                if active {
                    painter.line_segment([pos2(r.left() + 10.0, y0 + h - 1.0), pos2(r.right() - 10.0, y0 + h - 1.0)], stroke(2.0, p.accent));
                }
                if resp.double_clicked() {
                    action = Some(TabAction::Rename(i));
                } else if resp.clicked() && !active {
                    action = Some(TabAction::Switch(i));
                }
                // right-click menu
                resp.context_menu(|ui| {
                    ui.set_min_width(150.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.spacing_mut().interact_size.y = 30.0;
                    if ui.button("Rename").clicked() {
                        action = Some(TabAction::Rename(i));
                        ui.close_menu();
                    }
                    if ui.add_enabled(count < MAX_HIVES, egui::Button::new("Duplicate")).clicked() {
                        action = Some(TabAction::Duplicate(i));
                        ui.close_menu();
                    }
                    if ui.add_enabled(count > 1, egui::Button::new("Delete…")).clicked() {
                        action = Some(TabAction::AskDelete(i));
                        ui.close_menu();
                    }
                });
            }
            x += w + 2.0;
        }
        // the + button, hidden once you have the maximum number of hives
        if count < MAX_HIVES {
            let r = Rect::from_center_size(pos2(x + 18.0, y0 + h / 2.0 - 1.0), vec2(26.0, 26.0));
            let resp = ui.interact(r, ui.id().with("add_hive"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            painter.rect(r, Rounding::same(8.0), if resp.hovered() { p.border_hi } else { p.raised }, stroke(1.0, p.border));
            plus_minus(&painter, r.center(), true, p.text);
            if resp.clicked() {
                action = Some(TabAction::Add);
            }
        }
        // a hint on the right, if there's room for it
        let hint = "Right-click a tab to rename, copy or delete";
        if x + 60.0 + text_width(ui, hint, regular(12.0)) < inner.right() {
            painter.text(pos2(inner.right(), y0 + h / 2.0 - 1.0), Align2::RIGHT_CENTER, hint, regular(12.0), p.faint);
        }

        // Do what was clicked, now that we're done drawing the tabs.
        match action {
            Some(TabAction::Switch(i)) => self.switch_hive(i),
            Some(TabAction::Add) => {
                // new empty hive, opened straight away with its name ready to edit
                let name = self.unique_name(&format!("Hive {}", count + 1));
                self.settings.hives.push(Hive::new(&name));
                self.switch_hive(self.settings.hives.len() - 1);
                let i = self.settings.current;
                self.rename = Some((i, Edit { key: format!("hive{i}"), text: name, focused: false }));
            }
            Some(TabAction::Rename(i)) => {
                let name = self.settings.hives[i].name.clone();
                self.rename = Some((i, Edit { key: format!("hive{i}"), text: name, focused: false }));
            }
            Some(TabAction::Duplicate(i)) => {
                // the copy goes right after the original
                let mut copy = self.settings.hives[i].clone();
                copy.name = self.unique_name(&format!("{} copy", short(&copy.name, 18).trim_end_matches('…')));
                self.settings.hives.insert(i + 1, copy);
                self.switch_hive(i + 1);
            }
            Some(TabAction::AskDelete(i)) => self.confirm_delete = Some(i),
            None => {}
        }
    }

    /// The left panel: hive tabs, filter tabs, the bee cards and the
    /// message line with "Clear all".
    fn left_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.pal();
        ui.painter().rect(rect, Rounding::same(18.0), p.panel, stroke(1.0, p.border));
        let inner = rect.shrink(22.0);

        self.hive_tabs(ui, inner);

        // Filter tabs (All, Owned, Special, ...)
        let filter_top = inner.top() + 36.0 + 16.0;
        if let Some(i) = segmented(ui, &p, pos2(inner.left(), filter_top), &FILTERS, self.filter, 36.0, "filter") {
            self.filter = i;
            self.scroll_to_top = true;
        }

        // Bottom row: the status message and the "Clear all" button
        let btn_w = button_width(ui, "Clear all");
        let btn = Rect::from_min_size(pos2(inner.right() - btn_w, inner.bottom() - 38.0), vec2(btn_w, 38.0));
        if button(ui, &p, btn, "Clear all", Kind::Ghost, "clear") {
            self.clear_all();
        }
        let (text, color) = self.status();
        let galley = ui.fonts(|f| f.layout(text, regular(12.0), color, btn.left() - inner.left() - 24.0));
        let pos = pos2(inner.left(), btn.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);

        // The bee cards, in a scrolling area between the filters and the bottom row.
        // It starts GRID_PAD further left so the cards line up with the filter tabs.
        let area = Rect::from_min_max(pos2(inner.left() - GRID_PAD, filter_top + 44.0 + 14.0), pos2(inner.right(), btn.top() - 14.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(area);
        let mut sa = egui::ScrollArea::vertical()
            .id_salt("cards")
            .auto_shrink([false, false])
            .drag_to_scroll(false);
        if self.scroll_to_top {
            sa = sa.vertical_scroll_offset(0.0);
            self.scroll_to_top = false;
        }
        sa.show(&mut child, |ui| self.cards(ui));
    }

    /// The bee cards, grouped by rarity under a small header, showing only
    /// the bees that match the selected filter.
    fn cards(&mut self, ui: &mut Ui) {
        let p = self.pal();
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let filter = FILTERS[self.filter];
        let mut first = true;
        for (rar, names) in sections() {
            let visible: Vec<&String> = names
                .iter()
                .filter(|n| match filter {
                    "All" => true,
                    "Owned" => self.count(n) > 0,
                    f => f == rar.name(),
                })
                .collect();
            if visible.is_empty() {
                continue;
            }
            if !first {
                ui.add_space(14.0);
            }
            first = false;

            // Group header: coloured dot, rarity name, "N owned" and a thin line
            let (head, _) = ui.allocate_exact_size(vec2(GRID_W + 2.0 * GRID_PAD, 24.0), Sense::hover());
            let head = head.shrink2(vec2(GRID_PAD, 0.0));
            let painter = ui.painter().clone();
            let cy = head.center().y;
            painter.circle_filled(pos2(head.left() + 6.0, cy), 4.0, hex(render::rarity_dot(*rar)));
            let t = painter.text(pos2(head.left() + 18.0, cy), Align2::LEFT_CENTER, rar.name(), bold(15.0), p.text);
            let owned: u32 = names.iter().map(|n| self.count(n)).sum();
            let mut end = t.right();
            if owned > 0 {
                let o = painter.text(pos2(t.right() + 10.0, cy + 1.0), Align2::LEFT_CENTER, format!("{owned} owned"), regular(12.0), p.muted);
                end = o.right();
            }
            painter.line_segment([pos2(end + 14.0, cy), pos2(head.right(), cy)], stroke(1.0, p.border));
            ui.add_space(10.0);

            // the cards, 6 per row
            for row in visible.chunks(PER_ROW) {
                let (r, _) = ui.allocate_exact_size(vec2(GRID_W + 2.0 * GRID_PAD, CARD_H), Sense::hover());
                for (j, bee) in row.iter().enumerate() {
                    let x = GRID_PAD + j as f32 * (CARD_W + CARD_GAP);
                    let card = Rect::from_min_size(r.min + vec2(x, 0.0), vec2(CARD_W, CARD_H));
                    self.card(ui, card, bee);
                }
                ui.add_space(CARD_GAP);
            }
        }
    }

    /// One bee card: picture, name, and  −  count  +  underneath.
    /// Bees you own get a blue border; the others are dimmed.
    fn card(&mut self, ui: &mut Ui, rect: Rect, bee: &str) {
        let p = self.pal();
        let painter = ui.painter().clone();
        let value = self.count(bee);
        let owned = value > 0;

        // card background and rarity dot
        let (line, width) = if owned { (p.accent, 2.0) } else { (p.border, 1.0) };
        painter.rect(rect, Rounding::same(14.0), p.card, stroke(width, line));
        painter.circle_filled(rect.min + vec2(16.0, 16.0), 4.0, hex(render::rarity_dot(rarity_of(bee).unwrap())));

        // bee picture (faded if you don't own any)
        let pic = Rect::from_center_size(pos2(rect.center().x, rect.top() + 46.0), vec2(ICON, ICON));
        match self.bee_texture(ui.ctx(), bee) {
            Some(tex) => {
                let tint = if owned { Color32::WHITE } else { Color32::from_white_alpha(56) };
                painter.image(tex, pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
            }
            None => {
                // a bee added in bees.json with no picture: show its first letter
                let tile = pic.shrink(7.0);
                painter.rect_filled(tile, Rounding::same(12.0), p.raised);
                let letter: String = bee.chars().take(1).collect();
                painter.text(tile.center(), Align2::CENTER_CENTER, letter, bold(22.0), if owned { p.text } else { p.muted });
            }
        }
        painter.text(pos2(rect.center().x, rect.top() + 90.0), Align2::CENTER_CENTER, short(bee, 14), regular(12.0),
                     if owned { p.text } else { p.muted });

        // The − and + buttons. Click once for one step; hold to keep counting.
        let y = rect.bottom() - 24.0;
        let (pressed_now, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
        for (step, x) in [(-1i64, rect.left() + 24.0), (1, rect.right() - 24.0)] {
            let r = Rect::from_center_size(pos2(x, y), vec2(BTN, BTN));
            let resp = ui.interact(r, ui.id().with((bee, step)), Sense::click_and_drag());
            // greyed out at 0 (for −) or when the hive is full (for +)
            let enabled = if step < 0 { self.count(bee) > 0 } else { self.free() > 0 };
            let hot = enabled && resp.hovered();
            if hot {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            let plus = step > 0;
            let fill = if hot && plus { p.accent } else if hot { p.border_hi } else { p.raised };
            painter.rect(r, Rounding::same(8.0), fill, stroke(1.0, p.border));
            let fg = if hot && plus { p.on_accent } else if enabled { p.text } else { p.faint };
            plus_minus(&painter, r.center(), plus, fg);

            let over = resp.contains_pointer();
            if over && pressed_now {
                // Just pressed: change by one now, and start repeating after a short pause.
                let changed = self.set_count(bee, self.count(bee) as i64 + step);
                self.hold = Some(Hold { bee: bee.into(), step, next: self.now + 0.45, active: changed });
                ui.ctx().request_repaint();
            } else if let Some(h) = &self.hold {
                if h.bee == bee && h.step == step {
                    if down && over {
                        // Still held: one step every 0.08 s. Based on the clock, so a
                        // slow frame catches up instead of skipping steps.
                        while self.hold.as_ref().is_some_and(|h| h.active && self.now >= h.next) {
                            let changed = self.set_count(bee, self.count(bee) as i64 + step);
                            let h = self.hold.as_mut().unwrap();
                            h.next += 0.08;
                            h.active = changed; // stops at 0 or when the hive is full
                        }
                        ui.ctx().request_repaint();
                    } else {
                        self.hold = None; // let go, or the mouse moved off the button
                    }
                }
            }
        }

        // The count in the middle. Click it to type a number instead.
        let count_rect = Rect::from_center_size(pos2(rect.center().x, y), vec2(36.0, 28.0));
        let editing = self.count_edit.as_ref().is_some_and(|e| e.key == bee);
        if editing {
            let edit = self.count_edit.as_mut().unwrap();
            if let Some(result) = text_box(ui, &p, count_rect, edit, bold(15.0), true) {
                self.count_edit = None;
                if let Some(n) = result.and_then(|t| t.parse::<i64>().ok()) {
                    self.set_count(bee, n);
                }
            }
        } else {
            let resp = ui.interact(count_rect, ui.id().with(("count", bee)), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            painter.text(count_rect.center(), Align2::CENTER_CENTER, value.to_string(), bold(15.0),
                         if owned { p.text } else { p.faint });
            if resp.clicked() {
                self.count_edit = Some(Edit { key: bee.into(), text: value.to_string(), focused: false });
            }
        }
    }

    /// The right panel: the layout options, the hive preview (which you can
    /// click to swap and pin bees) and the Copy / Save PNG buttons.
    fn right_panel(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.pal();
        let painter = ui.painter().clone();
        painter.rect(rect, Rounding::same(18.0), p.panel, stroke(1.0, p.border));
        let inner = rect.shrink(22.0);

        // Title, and the Names / Pictures switch
        let opts = ["Names", "Pictures"];
        let seg_w = segmented_width(ui, &opts);
        painter.text(pos2(inner.left(), inner.top() + 19.0), Align2::LEFT_CENTER, "Preview", bold(15.0), p.text);
        let sel = if self.settings.hive_icons { 1 } else { 0 };
        if let Some(i) = segmented(ui, &p, pos2(inner.right() - seg_w, inner.top()), &opts, sel, 30.0, "view") {
            self.settings.hive_icons = i == 1;
            self.dirty = true;
        }

        // Layout options: Rarest bees, Fill and Middle column
        let layout = self.hive().layout;
        let mut new_layout = layout;
        let y1 = inner.top() + 38.0 + 14.0;
        let labels: Vec<&str> = Order::ALL.iter().map(|o| o.label()).collect();
        let cur = Order::ALL.iter().position(|o| *o == layout.order).unwrap();
        if let Some(i) = option_row(ui, &p, inner, y1, "Rarest bees", &labels, cur, "order") {
            new_layout.order = Order::ALL[i];
        }
        let y2 = y1 + 38.0 + 8.0;
        let labels: Vec<&str> = Fill::ALL.iter().map(|f| f.label()).collect();
        let cur = Fill::ALL.iter().position(|f| *f == layout.fill).unwrap();
        if let Some(i) = option_row(ui, &p, inner, y2, "Fill", &labels, cur, "fill") {
            new_layout.fill = Fill::ALL[i];
        }
        let y3 = y2 + 38.0 + 8.0;
        let labels: Vec<&str> = MiddleCol::ALL.iter().map(|m| m.label()).collect();
        let cur = MiddleCol::ALL.iter().position(|m| *m == layout.middle).unwrap();
        if let Some(i) = option_row(ui, &p, inner, y3, "Middle column", &labels, cur, "middle") {
            new_layout.middle = MiddleCol::ALL[i];
        }
        if new_layout != layout {
            self.hive_mut().layout = new_layout;
            self.dirty = true;
        }
        // Swaps & pins: Mirrored keeps the hive symmetrical, Free lets you
        // move single cells anywhere.
        let y4 = y3 + 38.0 + 8.0;
        let cur = if self.hive().mirror_edits { 0 } else { 1 };
        if let Some(i) = option_row(ui, &p, inner, y4, "Swaps & pins", &["Mirrored", "Free"], cur, "mirror_edits") {
            self.hive_mut().mirror_edits = i == 0;
            self.selected = None;
            self.flash(if i == 0 {
                "Swaps and pins now also apply to the mirrored cells."
            } else {
                "Free editing: swaps and pins only change the cells you click."
            });
            self.dirty = true;
        }
        let line_y = y4 + 38.0 + 12.0;
        painter.line_segment([pos2(inner.left(), line_y), pos2(inner.right(), line_y)], stroke(1.0, p.border));

        // Bottom row: a summary of your edits (or a hint), then Copy and Save PNG
        let save_w = button_width(ui, "Save PNG");
        let save = Rect::from_min_size(pos2(inner.right() - save_w, inner.bottom() - 38.0), vec2(save_w, 38.0));
        let copy_w = button_width(ui, "Copy");
        let copy = Rect::from_min_size(pos2(save.left() - 8.0 - copy_w, save.top()), vec2(copy_w, 38.0));
        if button(ui, &p, save, "Save PNG", Kind::Accent, "save") {
            self.save_png();
        }
        if button(ui, &p, copy, "Copy", Kind::Ghost, "copy") {
            self.copy_picture();
        }
        let (swaps, pins) = (self.hive().swaps.len(), self.hive().pins.len());
        let text_w = copy.left() - inner.left() - 12.0;
        if swaps + pins > 0 {
            // e.g. "2 swaps · 1 pin · not mirrored  Reset"
            let plural = |n: usize, w: &str| if n == 1 { format!("{n} {w}") } else { format!("{n} {w}s") };
            let mut summary = match (swaps, pins) {
                (0, _) => plural(pins, "pin"),
                (_, 0) => plural(swaps, "swap"),
                _ => format!("{} · {}", plural(swaps, "swap"), plural(pins, "pin")),
            };
            if self.grid.as_ref().is_some_and(|g| !data::is_mirrored(g)) {
                summary.push_str(" · not mirrored");
            }
            let s = painter.text(pos2(inner.left(), save.center().y), Align2::LEFT_CENTER, &summary, regular(12.0), p.muted);
            // "Reset" link: removes all swaps and pins from this hive
            let reset_pos = pos2(s.right() + 12.0, save.center().y);
            let reset_w = text_width(ui, "Reset", medium(12.0));
            let rr = Rect::from_min_size(pos2(reset_pos.x - 2.0, reset_pos.y - 10.0), vec2(reset_w + 4.0, 20.0));
            let resp = ui.interact(rr, ui.id().with("reset_edits"), Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            painter.text(reset_pos, Align2::LEFT_CENTER, "Reset", medium(12.0), if resp.hovered() { p.accent_hi } else { p.accent });
            if resp.clicked() {
                let h = self.hive_mut();
                h.swaps.clear();
                h.pins.clear();
                self.flash("Swaps and pins cleared.");
                self.selected = None;
                self.dirty = true;
            }
        } else {
            let hint = "Click two cells to swap them. Right-click to pin.";
            let galley = ui.fonts(|f| f.layout(hint.into(), regular(12.0), p.faint, text_w));
            let pos = pos2(inner.left(), save.center().y - galley.size().y / 2.0);
            painter.galley(pos, galley, p.faint);
        }

        // The hive picture. It's drawn at exactly the size it appears on
        // screen, pixel for pixel, so the text stays sharp.
        let area = Rect::from_min_max(pos2(inner.left(), line_y + 14.0), pos2(inner.right(), save.top() - 14.0));
        let Some(grid) = &self.grid else {
            self.preview = None;
            return;
        };
        let ppp = ui.ctx().pixels_per_point(); // screen pixels per interface unit (Windows scaling)
        let (w1, h1) = render::size(1.0, grid.len(), grid[0].len());
        let scale_px = (area.width() / w1).min(area.height() / h1) * ppp;
        let (wpx, hpx) = render::size(scale_px, grid.len(), grid[0].len());
        let key = PreviewKey {
            width: wpx.round() as u32,
            height: hpx.round() as u32,
            icons: self.settings.hive_icons,
            version: self.version,
        };
        // only redraw when the hive, the size or Names/Pictures changed
        if self.preview.as_ref().map(|(_, k)| *k) != Some(key) {
            let img = render::render(grid, key.icons, scale_px);
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            let tex = ui.ctx().load_texture("preview", ci, TextureOptions::NEAREST);
            self.preview = Some((tex, key));
        }
        let Some((tex, _)) = &self.preview else { return };
        let [w, h] = tex.size();
        let size = vec2(w as f32 / ppp, h as f32 / ppp);
        // line it up with whole screen pixels so nothing gets blurred
        let min = ((area.center() - size / 2.0) * ppp).round() / ppp;
        let img_rect = Rect::from_min_size(min, size);
        painter.image(tex.id(), img_rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);

        // --- Editing on the picture: click two cells to swap, right-click to pin ---

        // where each cell is on screen, so we know which one the mouse is over
        let center_of = |c: usize, r: usize| {
            let (x, y) = render::cell_center(scale_px, c, r);
            min + vec2(x, y) / ppp
        };
        let radius = render::cell_radius(scale_px) / ppp;
        let resp = ui.interact(img_rect, ui.id().with("preview_cells"), Sense::click());
        let hovered = resp.hover_pos().and_then(|pos| {
            (0..COLS)
                .flat_map(|c| (0..ROWS).map(move |r| (c, r)))
                .find(|&(c, r)| center_of(c, r).distance(pos) <= radius * 0.92)
        });
        if hovered.is_some() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        // In Mirrored mode a click means the cell and its mirror; in Free mode just the cell.
        let mirror = self.hive().mirror_edits;
        let cell_at = |c: usize, r: usize| if mirror { Cell::new(c, r) } else { Cell::raw(c, r) };
        let outline = |cells: Vec<(usize, usize)>, width: f32, color: Color32| {
            for (c, r) in cells {
                painter.add(Shape::closed_line(hex_points(center_of(c, r), radius - width / 2.0), stroke(width, color)));
            }
        };
        // white outline on hover, blue outline on the cell picked for a swap
        if let Some((c, r)) = hovered {
            outline(cell_at(c, r).covers(mirror), 1.5, Color32::from_white_alpha(140));
        }
        if let Some(sel) = self.selected {
            outline(sel.covers(mirror), 2.5, p.accent_hi);
        }
        // a small blue dot in the corner of every pinned cell
        for pin in &self.hive().pins {
            for (c, r) in pin.cell.covers(pin.mirrored) {
                let pc = center_of(c, r) + vec2(radius * 0.42, -radius * 0.48);
                let pr = (radius * 0.2).max(3.5);
                painter.circle(pc, pr, p.accent, stroke(1.0, Color32::WHITE));
                painter.circle_filled(pc, pr * 0.38, Color32::WHITE);
            }
        }

        let Some((c, r)) = hovered else { return };
        let cell = cell_at(c, r);
        let bee_here = grid[c][r].clone();
        let touched = cell.covers(mirror);
        if resp.clicked() {
            // Left click: the first click picks a cell, the second swaps them.
            match self.selected {
                _ if self.pinned(&touched) => self.flash("This cell is pinned. Right-click it to unpin it first."),
                None => self.selected = Some(cell),
                Some(s) if s == cell => self.selected = None, // clicked the same cell: cancel
                Some(s) if mirror && s.in_middle() != cell.in_middle() => {
                    self.flash("With Mirrored swaps, a middle-column cell only swaps with another middle-column cell. Switch to Free to move it anywhere.");
                    self.selected = Some(cell);
                }
                Some(s) => {
                    self.selected = None;
                    let same = s.covers(mirror).iter().zip(&touched).all(|(&(a, b), &(x, y))| grid[a][b] == grid[x][y]);
                    if same {
                        self.flash("Those cells already hold the same bee.");
                    } else {
                        self.hive_mut().swaps.push(Swap { a: s, b: cell, mirrored: mirror });
                        self.dirty = true;
                    }
                }
            }
        } else if resp.secondary_clicked() {
            // Right click: unpin if it's pinned, otherwise pin the bee that's there.
            if self.pinned(&[(c, r)]) {
                self.hive_mut().pins.retain(|p| !p.cell.covers(p.mirrored).contains(&(c, r)));
                self.flash(format!("Unpinned {bee_here}."));
            } else if bee_here == EMPTY {
                self.flash("Empty cells can't be pinned.");
            } else if self.pinned(&touched) {
                self.flash("Its mirrored cell is pinned. Unpin it first, or switch to Free.");
            } else {
                self.hive_mut().pins.push(Pin { cell, bee: bee_here.clone(), mirrored: mirror });
                self.flash(format!("Pinned {bee_here} here. It stays put when the hive changes."));
            }
            if self.selected == Some(cell) {
                self.selected = None;
            }
            self.dirty = true;
        }
    }

    /// The "Delete this hive?" box, shown over a darkened window.
    fn delete_dialog(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_delete else { return };
        let p = self.pal();
        let name = self.settings.hives[i].name.clone();
        let screen = ctx.screen_rect();
        let mut choice = None;
        egui::Area::new(egui::Id::new("delete_dialog"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::click()); // stops clicks reaching the app behind it
                let painter = ui.painter().clone();
                painter.rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(150));
                let card = Rect::from_center_size(screen.center(), vec2(380.0, 158.0));
                painter.rect(card, Rounding::same(16.0), p.panel, stroke(1.0, p.border_hi));
                let inner = card.shrink(22.0);
                painter.text(inner.min, Align2::LEFT_TOP, format!("Delete “{}”?", short(&name, 24)), bold(15.0), p.text);
                painter.text(inner.min + vec2(0.0, 28.0), Align2::LEFT_TOP,
                             "Its counts, layout and edits will be gone.\nThis can't be undone.", regular(12.0), p.muted);
                let del_w = button_width(ui, "Delete");
                let del = Rect::from_min_size(pos2(inner.right() - del_w, inner.bottom() - 38.0), vec2(del_w, 38.0));
                let cancel_w = button_width(ui, "Cancel");
                let cancel = Rect::from_min_size(pos2(del.left() - 8.0 - cancel_w, del.top()), vec2(cancel_w, 38.0));
                // Cancel or Escape closes it; Delete removes the hive
                if button(ui, &p, cancel, "Cancel", Kind::Ghost, "cancel_delete") || ui.input(|i| i.key_pressed(Key::Escape)) {
                    choice = Some(false);
                }
                if button(ui, &p, del, "Delete", Kind::Danger, "do_delete") {
                    choice = Some(true);
                }
            });
        match choice {
            Some(true) => {
                // remove it and open the tab next to it
                self.settings.hives.remove(i);
                let cur = self.settings.current;
                let new_cur = if cur > i || cur >= self.settings.hives.len() { cur.saturating_sub(1) } else { cur };
                self.confirm_delete = None;
                self.switch_hive(new_cur.min(self.settings.hives.len() - 1));
                self.flash(format!("Deleted {name}."));
            }
            Some(false) => self.confirm_delete = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    /// Runs every time the window is redrawn: lays out both panels and
    /// handles anything that was clicked.
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.now = ctx.input(|i| i.time);
        self.refresh_layout();
        let p = self.pal();
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(p.bg))
            .show(ctx, |ui| {
                // left panel has a fixed width, the right one gets the rest
                let full = ui.max_rect();
                let body_top = full.top() + 24.0;
                let left_w = GRID_W + GRID_PAD + 2.0 * 22.0 + 16.0;
                let left = Rect::from_min_max(pos2(full.left() + 24.0, body_top), pos2(full.left() + 24.0 + left_w, full.bottom() - 24.0));
                let right = Rect::from_min_max(pos2(left.right() + 24.0, body_top), pos2(full.right() - 24.0, full.bottom() - 24.0));
                self.left_panel(ui, left);
                self.right_panel(ui, right);
            });
        self.delete_dialog(ctx);

        // Something was clicked: rebuild the hive and redraw straight away.
        if self.dirty {
            self.refresh_layout();
            ctx.request_repaint();
        }
        // Redraw again when the current message should disappear.
        if let Some((_, until)) = self.flash {
            if self.now < until {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - self.now));
            }
        }
    }

    /// Only the window's size and position are remembered between runs.
    fn persist_egui_memory(&self) -> bool {
        false
    }
}

/// Starts the app: loads the bee list, then opens the window.
fn main() -> eframe::Result {
    // Use bees.json next to the program if there is one, otherwise the built-in list.
    // If the file has a mistake, the app says so when it opens.
    let mut note = None;
    match std::fs::read_to_string(assets::app_dir().join("bees.json")) {
        Ok(text) => match Catalog::from_json(&text) {
            Ok(c) => data::set_catalog(c),
            Err(e) => note = Some(format!("{e}. Using the built-in bee list.")),
        },
        Err(_) => {} // no bees.json: use the built-in list
    }

    // Window title, starting size, smallest size and icon.
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).map(|i| i.to_rgba8()).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Hive Planner")
        .with_inner_size([1340.0, 940.0])
        .with_min_inner_size([1220.0, 720.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() });
    }
    let options = eframe::NativeOptions { viewport, persist_window: true, ..Default::default() };
    eframe::run_native("Hive Planner", options, Box::new(|cc| Ok(Box::new(App::new(cc, note)))))
}

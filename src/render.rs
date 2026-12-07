//! Draws the hive picture: the preview on the right and the image you save
//! or copy. It's the same drawing, just at different sizes.

use crate::assets;
use crate::data::{rarity_of, Rarity, EMPTY, PLACEMENT_ORDER};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, StrokeDash, Transform,
};

/// Colours used in the picture. Each cell colour is (fill, outline, text).
pub struct HiveColors {
    pub bg: u32,
    pub text: u32,
    pub muted: u32,
    pub axis: u32,
    // one entry per rarity, in this order: Rare, Epic, Legendary, Mythic, Exotic, Special, then empty cells
    cells: [(u32, u32, u32); 7],
}

// The dark colour scheme.
const COLORS: HiveColors = HiveColors {
    bg: 0x111726,
    text: 0xe9edf5,
    muted: 0x8089a0,
    axis: 0x2a3348,
    cells: [
        (0x444441, 0x888780, 0xF1EFE8),
        (0x633806, 0xBA7517, 0xFAEEDA),
        (0x085041, 0x1D9E75, 0xE1F5EE),
        (0x3C3489, 0x7F77DD, 0xEEEDFE),
        (0x72243E, 0xD4537E, 0xFBEAF0),
        (0x27500A, 0x639922, 0xEAF3DE),
        (0x161d2e, 0x2a3348, 0x4b546a),
    ],
};

impl HiveColors {
    /// Colours for a cell of this rarity (None = empty cell).
    pub fn cell(&self, rarity: Option<Rarity>) -> (u32, u32, u32) {
        let i = match rarity {
            Some(Rarity::Rare) => 0,
            Some(Rarity::Epic) => 1,
            Some(Rarity::Legendary) => 2,
            Some(Rarity::Mythic) => 3,
            Some(Rarity::Exotic) => 4,
            Some(Rarity::Special) => 5,
            None => 6,
        };
        self.cells[i]
    }
}

/// Colour of the little rarity dot on bee cards and section headers.
pub fn rarity_dot(r: Rarity) -> u32 {
    COLORS.cell(Some(r)).1
}

// Turns a hex number like 0x111726 into a colour.
fn color(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

// A smooth-edged brush in the given colour.
fn paint(hex: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(hex));
    p.anti_alias = true;
    p
}

// Where a piece of text is placed relative to the point you give.
#[derive(Clone, Copy)]
enum Anchor {
    Middle,     // the point is the centre of the text
    LeftMiddle, // the text starts at the point and is centred vertically on it
}

/// Writes text onto the picture using the Poppins font.
struct TextPainter {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
}

impl TextPainter {
    fn new() -> Self {
        Self {
            regular: FontRef::try_from_slice(assets::FONT_REGULAR).unwrap(),
            bold: FontRef::try_from_slice(assets::FONT_BOLD).unwrap(),
        }
    }

    fn font(&self, bold: bool) -> &FontRef<'static> {
        if bold { &self.bold } else { &self.regular }
    }

    /// Converts a normal font size into the size the font library expects,
    /// so text comes out the same size as in the Python version.
    fn scale(&self, size: f32, bold: bool) -> PxScale {
        let f = self.font(bold);
        PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.0))
    }

    /// How wide a piece of text will be, in pixels.
    fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        let f = self.font(bold).as_scaled(self.scale(size, bold));
        let mut w = 0.0;
        let mut prev = None;
        for ch in text.chars() {
            let id = f.glyph_id(ch);
            // kerning: small spacing fixes between some letter pairs
            if let Some(p) = prev {
                w += f.kern(p, id);
            }
            w += f.h_advance(id);
            prev = Some(id);
        }
        w
    }

    /// Draws text at (x, y) in the given colour, one letter at a time.
    fn draw(&self, pm: &mut Pixmap, text: &str, x: f32, y: f32, size: f32, bold: bool, hex: u32, anchor: Anchor) {
        let font = self.font(bold);
        let scale = self.scale(size, bold);
        let f = font.as_scaled(scale);
        let w = self.width(text, size, bold);
        let mut pen_x = match anchor {
            Anchor::Middle => x - w / 2.0,
            Anchor::LeftMiddle => x,
        };
        // Put the baseline so that capital letters sit centred on y.
        let cap = f.ascent() * 0.72;
        let baseline = y + cap / 2.0;
        let (r, g, b) = ((hex >> 16) as f32, ((hex >> 8) & 0xff) as f32, (hex & 0xff) as f32);
        let (pw, ph) = (pm.width() as i32, pm.height() as i32);
        let data = pm.data_mut();
        let mut prev = None;
        for ch in text.chars() {
            let id = f.glyph_id(ch);
            if let Some(p) = prev {
                pen_x += f.kern(p, id);
            }
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen_x, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bb = outline.px_bounds();
                // The font library tells us how much of each pixel the letter
                // covers; we blend the text colour in by that amount.
                outline.draw(|gx, gy, cov| {
                    let px = bb.min.x as i32 + gx as i32;
                    let py = bb.min.y as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= pw || py >= ph {
                        return; // outside the picture
                    }
                    let a = cov.clamp(0.0, 1.0);
                    let i = ((py * pw + px) * 4) as usize;
                    for (k, c) in [r, g, b].iter().enumerate() {
                        let dst = data[i + k] as f32;
                        data[i + k] = (c * a + dst * (1.0 - a)).round() as u8;
                    }
                    let da = data[i + 3] as f32;
                    data[i + 3] = (255.0 * a + da * (1.0 - a)).round() as u8;
                });
            }
            pen_x += f.h_advance(id);
            prev = Some(id);
        }
    }
}

// Outline of a rectangle with rounded corners (used for the legend squares).
fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> tiny_skia::Path {
    let k = 0.552_284_8 * r; // makes each corner curve a near-perfect quarter circle
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish().unwrap()
}

/// A bee's picture shrunk to `size` x `size`, ready to paste into a cell.
fn icon_pixmap(name: &str, size: u32) -> Option<Pixmap> {
    let img = assets::bee_image(name)?;
    let img = image::imageops::resize(&img, size, size, image::imageops::FilterType::Lanczos3);
    let mut pm = Pixmap::new(size, size)?;
    for (dst, src) in pm.pixels_mut().iter_mut().zip(img.pixels()) {
        let [r, g, b, a] = src.0;
        *dst = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    Some(pm)
}

/// How big the saved / copied picture is (2 = twice the base size).
/// The preview uses whatever size fits on screen instead.
pub const SAVE_SCALE: f32 = 2.0;

/// Width and height of the whole picture in pixels. At scale 1 each
/// hexagon is 80 px wide.
pub fn size(scale: f32, cols: usize, rows: usize) -> (f32, f32) {
    let s = 40.0 * scale;
    let h = s * 3f32.sqrt();
    let m = 24.0 * scale;
    let width = 2.0 * m + (cols as f32 - 1.0) * 1.5 * s + 2.0 * s;
    // the legend gets room for two rows (it wraps when there are many rarities)
    let height = m + 40.0 * scale + rows as f32 * h + h / 2.0 + 66.0 * scale + m;
    (width, height)
}

/// Where the centre of a cell is in the picture. Every other column sits
/// half a cell higher, which gives the honeycomb shape.
pub fn cell_center(scale: f32, col: usize, row: usize) -> (f32, f32) {
    let s = 40.0 * scale;
    let h = s * 3f32.sqrt();
    let m = 24.0 * scale;
    let top = m + 40.0 * scale;
    let cx = m + s + col as f32 * 1.5 * s;
    let cy = top + h + row as f32 * h - if col % 2 == 1 { h / 2.0 } else { 0.0 };
    (cx, cy)
}

/// How big a drawn hexagon is (centre to corner). The app uses it to tell
/// which cell you clicked.
pub fn cell_radius(scale: f32) -> f32 {
    37.0 * scale
}

/// Draws the whole hive picture: title, hexagons, mirror line and legend.
/// `icons` puts bee pictures in the cells instead of names. The preview is
/// drawn at its exact on-screen size so the text stays sharp.
pub fn render(grid: &[Vec<String>], icons: bool, scale: f32) -> image::RgbaImage {
    let t = &COLORS;
    let tp = TextPainter::new();
    let cols = grid.len();
    let rows = grid[0].len();
    let s = 40.0 * scale; // spacing between hexagons
    let r = cell_radius(scale); // hexagons are drawn a bit smaller, leaving a gap
    let h = s * 3f32.sqrt(); // height of one row
    let m = 24.0 * scale; // outer margin
    let title_h = 40.0 * scale;
    let legend_h = 66.0 * scale; // room for two legend rows
    let line = scale.max(0.8); // outline thickness, never too thin to see

    let (w, hh) = size(scale, cols, rows);
    let (width, height) = (w.round().max(1.0) as u32, hh.round().max(1.0) as u32);
    let grid_h = rows as f32 * h + h / 2.0;

    // Start with a plain background.
    let mut pm = Pixmap::new(width, height).unwrap();
    pm.fill(color(t.bg));

    // Title: "N bees / 55 slots"
    let bees = grid.iter().flatten().filter(|n| n.as_str() != EMPTY).count();
    tp.draw(&mut pm, &format!("{bees} bees  /  {} slots", cols * rows), width as f32 / 2.0,
            m + title_h / 2.0 - 4.0 * scale, 18.0 * scale, true, t.text, Anchor::Middle);

    let top = m + title_h;

    // Dashed line down the middle column, showing where the hive mirrors.
    let ax = m + s + (cols / 2) as f32 * 1.5 * s;
    let mut pb = PathBuilder::new();
    pb.move_to(ax, top);
    pb.line_to(ax, top + grid_h);
    let stroke = Stroke {
        width: line,
        dash: StrokeDash::new(vec![8.0 * scale, 8.0 * scale], 0.0),
        ..Default::default()
    };
    pm.stroke_path(&pb.finish().unwrap(), &paint(t.axis), &stroke, Transform::identity(), None);

    // The cells: a coloured hexagon each, with the bee's name or picture.
    let icon_size = ((1.45 * r).round() as u32).max(1);
    let mut icon_cache: std::collections::HashMap<String, Option<Pixmap>> = Default::default();
    for (ci, col) in grid.iter().enumerate() {
        for (ri, name) in col.iter().enumerate() {
            let (cx, cy) = cell_center(scale, ci, ri);
            // the six corners of the hexagon
            let mut pb = PathBuilder::new();
            for k in 0..6 {
                let a = std::f32::consts::PI / 3.0 * k as f32;
                let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
                if k == 0 { pb.move_to(x, y) } else { pb.line_to(x, y) }
            }
            pb.close();
            let hex = pb.finish().unwrap();
            let (fill, outline, text) = t.cell(rarity_of(name));
            pm.fill_path(&hex, &paint(fill), FillRule::Winding, Transform::identity(), None);
            let st = Stroke { width: line, ..Default::default() };
            pm.stroke_path(&hex, &paint(outline), &st, Transform::identity(), None);
            if name == EMPTY {
                continue; // empty cells stay blank
            }
            // Pictures mode: paste the bee's picture (falls back to the name if it has none).
            if icons {
                let icon = icon_cache.entry(name.clone()).or_insert_with(|| icon_pixmap(name, icon_size));
                if let Some(icon) = icon {
                    let (x, y) = ((cx - icon_size as f32 / 2.0) as i32, (cy - icon_size as f32 / 2.0) as i32);
                    pm.draw_pixmap(x, y, icon.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                    continue;
                }
            }
            // Names mode: shrink long names until they fit in the hexagon.
            let mut size = 13.0 * scale;
            while tp.width(name, size, false) > 1.6 * r && size > 8.0 * scale {
                size -= scale;
            }
            tp.draw(&mut pm, name, cx, cy, size, false, text, Anchor::Middle);
        }
    }

    // Legend at the bottom: a coloured square and name for each rarity in the hive.
    let present: Vec<Rarity> = PLACEMENT_ORDER
        .iter()
        .copied()
        .filter(|rar| grid.iter().flatten().any(|n| rarity_of(n) == Some(*rar)))
        .collect();
    let fsize = 13.0 * scale;
    let sw = 14.0 * scale;
    let gap = 18.0 * scale;
    let row_gap = 22.0 * scale;
    // Up to three rarities per row, so the legend never gets wider than the
    // picture. With one row it sits in the middle of the legend space.
    let lines: Vec<&[Rarity]> = present.chunks(3).collect();
    let first_y = top + grid_h + legend_h / 2.0 - (lines.len() as f32 - 1.0) * row_gap / 2.0;
    for (li, line) in lines.iter().enumerate() {
        // measure the row first so it can be centred
        let widths: Vec<f32> =
            line.iter().map(|rar| sw + 6.0 * scale + tp.width(rar.name(), fsize, false)).collect();
        let mut x = (width as f32 - (widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0))) / 2.0;
        let ly = first_y + li as f32 * row_gap;
        for (rar, w) in line.iter().zip(widths) {
            let (fill, outline, _) = t.cell(Some(*rar));
            let path = rounded_rect(x, ly - sw / 2.0, sw, sw, 3.0 * scale);
            pm.fill_path(&path, &paint(fill), FillRule::Winding, Transform::identity(), None);
            let st = Stroke { width: (scale / 2.0).max(0.6), ..Default::default() };
            pm.stroke_path(&path, &paint(outline), &st, Transform::identity(), None);
            tp.draw(&mut pm, rar.name(), x + sw + 6.0 * scale, ly, fsize, false, t.muted, Anchor::LeftMiddle);
            x += w + gap;
        }
    }

    // Copy the drawing into a normal image the rest of the app can use.
    let mut out = image::RgbaImage::new(width, height);
    for (dst, src) in out.pixels_mut().zip(pm.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

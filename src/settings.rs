//! Saving and loading hive_counts.json, the file next to the program that keeps
//! your hives (counts, layout, swaps and pins) and the Names/Pictures choice.
//! Files from older versions of the app still load.

use crate::assets::app_dir;
use crate::data::{rarity_of, Cell, Fill, LayoutOptions, MiddleCol, Order, Pin, Swap, COLS, ROWS};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

// How many hive tabs you can have.
pub const MAX_HIVES: usize = 6;

/// One saved hive: what you own, how it's laid out and your manual edits.
#[derive(Clone)]
pub struct Hive {
    pub name: String,
    pub counts: BTreeMap<String, u32>,
    pub layout: LayoutOptions,
    pub swaps: Vec<Swap>,
    pub pins: Vec<Pin>,
    /// True: new swaps and pins also change the mirrored cell (keeps symmetry).
    /// False: they only change the cell you click (Free mode).
    pub mirror_edits: bool,
}

impl Hive {
    /// An empty hive with default layout options.
    pub fn new(name: &str) -> Hive {
        Hive {
            name: name.to_string(),
            counts: BTreeMap::new(),
            layout: LayoutOptions::default(),
            swaps: Vec::new(),
            pins: Vec::new(),
            mirror_edits: true,
        }
    }
}

/// Everything that gets saved: all hives, which tab is open, and Names/Pictures.
pub struct Settings {
    pub hives: Vec<Hive>,
    pub current: usize,
    pub hive_icons: bool,
}

// Where the save file lives.
fn path() -> std::path::PathBuf {
    app_dir().join("hive_counts.json")
}

// Turns saved numbers into a cell, ignoring anything outside the hive.
fn cell_ok(c: usize, r: usize, mirrored: bool) -> Option<Cell> {
    (c < COLS && r < ROWS).then(|| if mirrored { Cell::new(c, r) } else { Cell::raw(c, r) })
}

/// Reads one hive from the file. Also works on old files that stored
/// everything at the top level instead of in a list of hives.
fn read_hive(data: &Map<String, Value>, default_name: &str) -> Hive {
    let mut h = Hive::new(data.get("name").and_then(|v| v.as_str()).unwrap_or(default_name));
    // Bee counts. The very first version saved just {"Bee": count, ...}.
    let counts = match data.get("counts") {
        Some(Value::Object(c)) => c.clone(),
        _ => data.clone(),
    };
    for (name, v) in counts {
        // keep only bees we know and counts above zero
        if rarity_of(&name).is_some() {
            if let Some(n) = v.as_i64() {
                if n > 0 {
                    h.counts.insert(name, n as u32);
                }
            }
        }
    }
    // Layout options, saved as lowercase words like "top" or "rows".
    let text = |key: &str| data.get(key).and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
    let order = match text("order").as_str() {
        "center" => "middle".to_string(), // version 1.0 called it "center"
        o => o.to_string(),
    };
    if let Some(o) = Order::ALL.into_iter().find(|o| o.label().to_lowercase() == order) {
        h.layout.order = o;
    }
    if let Some(f) = Fill::ALL.into_iter().find(|f| f.label().to_lowercase() == text("fill")) {
        h.layout.fill = f;
    }
    if let Some(m) = MiddleCol::ALL.into_iter().find(|m| m.label().to_lowercase() == text("middle")) {
        h.layout.middle = m;
    }
    // Swaps are saved as [col1, row1, col2, row2]. A fifth number 0 means it
    // was made in Free mode; without it the swap is mirrored.
    for s in data.get("swaps").and_then(|v| v.as_array()).into_iter().flatten() {
        let n: Vec<usize> = s.as_array().into_iter().flatten().filter_map(|x| x.as_u64()).map(|x| x as usize).collect();
        let mirrored = n.get(4) != Some(&0);
        if let [c1, r1, c2, r2, ..] = n[..] {
            if let (Some(a), Some(b)) = (cell_ok(c1, r1, mirrored), cell_ok(c2, r2, mirrored)) {
                h.swaps.push(Swap { a, b, mirrored });
            }
        }
    }
    // Pins are saved as {"col", "row", "bee", "mirror"}. Old pins had no
    // "mirror" and were always mirrored.
    for p in data.get("pins").and_then(|v| v.as_array()).into_iter().flatten() {
        let col = p.get("col").and_then(|v| v.as_u64()).unwrap_or(99) as usize;
        let row = p.get("row").and_then(|v| v.as_u64()).unwrap_or(99) as usize;
        let bee = p.get("bee").and_then(|v| v.as_str()).unwrap_or("");
        let mirrored = p.get("mirror").and_then(|v| v.as_bool()).unwrap_or(true);
        if let Some(cell) = cell_ok(col, row, mirrored) {
            if rarity_of(bee).is_some() {
                h.pins.push(Pin { cell, bee: bee.to_string(), mirrored });
            }
        }
    }
    h.mirror_edits = data.get("mirror_edits").and_then(|v| v.as_bool()).unwrap_or(true);
    h
}

/// Loads the save file. With no file (or a broken one) the app starts blank
/// with one empty hive called "Main".
pub fn load() -> Settings {
    let mut s = Settings { hives: vec![Hive::new("Main")], current: 0, hive_icons: false };
    let Ok(text) = std::fs::read_to_string(path()) else { return s };
    let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&text) else { return s };

    s.hive_icons = data.get("hive_icons").and_then(|v| v.as_bool()).unwrap_or(false);
    match data.get("hives").and_then(|v| v.as_array()) {
        // Current format: a list of hives plus the open tab.
        Some(list) if !list.is_empty() => {
            s.hives = list
                .iter()
                .filter_map(|v| v.as_object())
                .take(MAX_HIVES)
                .enumerate()
                .map(|(i, h)| read_hive(h, &format!("Hive {}", i + 1)))
                .collect();
            if s.hives.is_empty() {
                s.hives.push(Hive::new("Main"));
            }
            let cur = data.get("current").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            s.current = cur.min(s.hives.len() - 1);
        }
        // Older file with a single hive: load it as "Main".
        _ => s.hives = vec![read_hive(&data, "Main")],
    }
    s
}

// One hive as JSON, in the same shape read_hive() expects.
fn hive_json(h: &Hive) -> Value {
    let counts: Map<String, Value> = h.counts.iter().filter(|(_, v)| **v > 0).map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({
        "name": h.name,
        "counts": counts,
        "order": h.layout.order.label().to_lowercase(),
        "fill": h.layout.fill.label().to_lowercase(),
        "middle": h.layout.middle.label().to_lowercase(),
        "swaps": h.swaps.iter().map(|s| {
            if s.mirrored { json!([s.a.col, s.a.row, s.b.col, s.b.row]) } else { json!([s.a.col, s.a.row, s.b.col, s.b.row, 0]) }
        }).collect::<Vec<_>>(),
        "pins": h.pins.iter().map(|p| json!({"col": p.cell.col, "row": p.cell.row, "bee": p.bee, "mirror": p.mirrored})).collect::<Vec<_>>(),
        "mirror_edits": h.mirror_edits,
    })
}

/// Writes everything to hive_counts.json. Called after every change.
pub fn save(s: &Settings) {
    let cur = &s.hives[s.current];
    let data = json!({
        "hives": s.hives.iter().map(hive_json).collect::<Vec<_>>(),
        "current": s.current,
        "hive_icons": s.hive_icons,
        // The open hive's counts are also saved at the top level, so older
        // versions of the app can still open this file.
        "counts": hive_json(cur)["counts"].clone(),
        "theme": "dark",
    });
    if let Ok(text) = serde_json::to_string_pretty(&data) {
        let _ = std::fs::write(path(), text);
    }
}

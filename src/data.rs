//! The bee list, the layout options and the code that works out where each
//! bee goes so the hive comes out symmetrical.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::OnceLock;

// The hive is 5 columns by 11 rows. The middle column (index 2) is the mirror line.
pub const COLS: usize = 5;
pub const ROWS: usize = 11;
pub const MID: usize = COLS / 2;
pub const CAPACITY: u32 = (COLS * ROWS) as u32;
// Name used for cells with no bee in them.
pub const EMPTY: &str = "(empty)";

// The whole hive: grid[col][row] is the name of the bee in that cell.
pub type Grid = Vec<Vec<String>>;

// ---------------------------------------------------------------------------
// Rarities and the bee list
// ---------------------------------------------------------------------------

/// The bee rarities in the game.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rarity {
    Rare,
    Epic,
    Legendary,
    Mythic,
    Exotic,
    Special,
}

impl Rarity {
    /// All rarities, from most common to rarest, like the in-game bee index.
    pub const ALL: [Rarity; 6] =
        [Rarity::Rare, Rarity::Epic, Rarity::Legendary, Rarity::Mythic, Rarity::Exotic, Rarity::Special];

    /// The rarity's name as shown in the app.
    pub fn name(self) -> &'static str {
        match self {
            Rarity::Rare => "Rare",
            Rarity::Epic => "Epic",
            Rarity::Legendary => "Legendary",
            Rarity::Mythic => "Mythic",
            Rarity::Exotic => "Exotic",
            Rarity::Special => "Special",
        }
    }
}

/// The order rarities are placed in the hive, first to last.
/// Special sits between Mythic and Legendary.
pub const PLACEMENT_ORDER: [Rarity; 6] = [
    Rarity::Exotic,
    Rarity::Mythic,
    Rarity::Special,
    Rarity::Legendary,
    Rarity::Epic,
    Rarity::Rare,
];

/// The bee list that comes with the app, used when there's no bees.json.
const BUILTIN: [(Rarity, &[&str]); 6] = [
    (Rarity::Rare, &["Bomber", "Calcite", "Cobalt", "Crimsite", "Florist", "Hasty", "Magnetic"]),
    (Rarity::Epic, &["Fire", "Frosty", "Nimbus", "Snowman", "Wraith"]),
    (Rarity::Legendary, &["Cometic", "Dragon", "Gardener", "Taro", "Tsunami", "Volcanic"]),
    (Rarity::Mythic, &["Crystal", "Eclipse", "Ember", "Hydra", "Mirror", "Nebula"]),
    (Rarity::Exotic, &["Cybernetic", "Infernal", "Leviathan", "Mecha", "Royal", "Techno"]),
    (Rarity::Special, &["Celestial", "Gummy"]),
];

/// Every bee the app knows about, grouped by rarity.
pub struct Catalog {
    pub groups: Vec<(Rarity, Vec<String>)>,
}

impl Catalog {
    /// The built-in bee list.
    pub fn builtin() -> Catalog {
        Catalog {
            groups: BUILTIN.iter().map(|(r, n)| (*r, n.iter().map(|s| s.to_string()).collect())).collect(),
        }
    }

    /// Reads a bee list from bees.json, which looks like
    /// `{"Rare": ["Bomber", ...], "Epic": [...], ...}`.
    /// Returns a readable error if the file is wrong.
    pub fn from_json(text: &str) -> Result<Catalog, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("bees.json: {e}"))?;
        let obj = value.as_object().ok_or("bees.json must be an object like {\"Rare\": [\"Bomber\"]}")?;
        let mut groups: Vec<(Rarity, Vec<String>)> = Rarity::ALL.iter().map(|r| (*r, Vec::new())).collect();
        let mut seen = HashSet::new();
        for (key, list) in obj {
            // the rarity name, ignoring upper/lower case
            let rarity = Rarity::ALL
                .into_iter()
                .find(|r| r.name().eq_ignore_ascii_case(key.trim()))
                .ok_or_else(|| format!("bees.json: unknown rarity \"{key}\""))?;
            let names = list.as_array().ok_or_else(|| format!("bees.json: \"{key}\" must be a list of names"))?;
            for n in names {
                let name = n.as_str().ok_or_else(|| format!("bees.json: names in \"{key}\" must be text"))?.trim();
                // skip blanks and bees that are listed twice
                if !name.is_empty() && name != EMPTY && seen.insert(name.to_lowercase()) {
                    groups.iter_mut().find(|(r, _)| *r == rarity).unwrap().1.push(name.to_string());
                }
            }
        }
        if seen.is_empty() {
            return Err("bees.json has no bees".into());
        }
        Ok(Catalog { groups })
    }
}

// The bee list in use. It's set once when the app starts.
static CATALOG: OnceLock<Catalog> = OnceLock::new();

/// The bee list in use: bees.json if it loaded, otherwise the built-in one.
pub fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(Catalog::builtin)
}

/// Sets the bee list. Only works once, at startup, before anything uses it.
pub fn set_catalog(c: Catalog) {
    let _ = CATALOG.set(c);
}

/// The rarity of a bee, or None if it isn't in the list (e.g. an empty cell).
pub fn rarity_of(name: &str) -> Option<Rarity> {
    catalog().groups.iter().find(|(_, names)| names.iter().any(|n| n == name)).map(|(r, _)| *r)
}

/// Used for sorting bees: rarest first, then by name. Empty cells go last.
fn rank(name: &str) -> (usize, String) {
    match rarity_of(name) {
        Some(r) => (PLACEMENT_ORDER.iter().position(|x| *x == r).unwrap(), name.to_string()),
        None => (99, name.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Layout options
// ---------------------------------------------------------------------------

/// "Rarest bees": where in the hive the rarest bees go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    Top,
    Bottom,
    /// In the middle rows
    Middle,
    /// As close to the centre of the hive as possible, in rings
    Core,
}

/// "Fill": how bees of the same kind are grouped on the sides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fill {
    /// Same bees side by side, row after row
    Rows,
    /// Same bees stacked down a column, inner columns first
    Columns,
    /// Bee types take turns, so they're mixed across the hive
    Spread,
    /// Rarest bees on every other cell, the rest fill the gaps
    Checker,
}

/// "Middle column": how the middle column is arranged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MiddleCol {
    /// Same rarity order as the sides
    Sorted,
    /// Reads the same from top and bottom, as far as the counts allow
    Mirrored,
}

impl Order {
    /// All choices, in the order the buttons show them.
    pub const ALL: [Order; 4] = [Order::Top, Order::Bottom, Order::Middle, Order::Core];
    /// Button text (also what's saved in the file).
    pub fn label(self) -> &'static str {
        match self {
            Order::Top => "Top",
            Order::Bottom => "Bottom",
            Order::Middle => "Middle",
            Order::Core => "Core",
        }
    }
}

impl Fill {
    /// All choices, in the order the buttons show them.
    pub const ALL: [Fill; 4] = [Fill::Rows, Fill::Columns, Fill::Spread, Fill::Checker];
    /// Button text (also what's saved in the file).
    pub fn label(self) -> &'static str {
        match self {
            Fill::Rows => "Rows",
            Fill::Columns => "Columns",
            Fill::Spread => "Spread",
            Fill::Checker => "Checker",
        }
    }
}

impl MiddleCol {
    /// All choices, in the order the buttons show them.
    pub const ALL: [MiddleCol; 2] = [MiddleCol::Sorted, MiddleCol::Mirrored];
    /// Button text (also what's saved in the file).
    pub fn label(self) -> &'static str {
        match self {
            MiddleCol::Sorted => "Sorted",
            MiddleCol::Mirrored => "Mirrored",
        }
    }
}

/// The three layout choices together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayoutOptions {
    pub order: Order,
    pub fill: Fill,
    pub middle: MiddleCol,
}

impl Default for LayoutOptions {
    /// New hives start with Top / Rows / Sorted.
    fn default() -> Self {
        Self { order: Order::Top, fill: Fill::Rows, middle: MiddleCol::Sorted }
    }
}

// ---------------------------------------------------------------------------
// Building the hive
// ---------------------------------------------------------------------------

/// Works out where every bee goes. The left and right halves are mirror
/// images of each other:
///
/// * columns 1 and 5 match, and so do 2 and 4, so the sides hold bees in pairs
/// * a bee with an odd count puts its extra bee in the middle column
/// * any middle cells left over are filled with pairs
///
/// Returns an error message if the counts can't make a symmetrical hive.
pub fn plan_hive(counts: &BTreeMap<String, u32>, opts: LayoutOptions) -> Result<Grid, String> {
    let (cols, rows) = (COLS, ROWS);
    let capacity = CAPACITY;
    let mut items: BTreeMap<String, u32> =
        counts.iter().filter(|(_, c)| **c > 0).map(|(n, c)| (n.clone(), *c)).collect();
    let total: u32 = items.values().sum();

    // Check the total, and count the unused slots as "empty" bees.
    if total == 0 {
        return Err("Enter at least one bee.".into());
    }
    if total > capacity {
        return Err(format!("{} too many bees: the hive has {} slots.", total - capacity, capacity));
    }
    if total < capacity {
        items.insert(EMPTY.to_string(), capacity - total);
    }

    // Step 1: every bee with an odd count puts one bee in the middle column.
    // If there are more of those than middle cells, it can't be symmetrical.
    let mut odd: Vec<String> = items.iter().filter(|(_, c)| **c % 2 == 1).map(|(n, _)| n.clone()).collect();
    if odd.len() > rows {
        odd.sort_by_key(|n| rank(n));
        return Err(format!(
            "{} bee types have an odd count, but the middle column has only {} cells. \
             Make some counts even: {}",
            odd.len(),
            rows,
            odd.join(", ")
        ));
    }
    let mut remaining = items.clone();
    let mut center: Vec<String> = Vec::new();
    for n in &odd {
        center.push(n.clone());
        *remaining.get_mut(n).unwrap() -= 1;
    }

    // Step 2: fill the rest of the middle column two at a time.
    let mut need = rows - center.len(); // always an even number
    // Empty slots go in the middle first, so real bees spread out on the sides.
    while need > 0 && remaining.get(EMPTY).copied().unwrap_or(0) >= 2 {
        center.push(EMPTY.into());
        center.push(EMPTY.into());
        *remaining.get_mut(EMPTY).unwrap() -= 2;
        need -= 2;
    }
    // Then take one pair from each of the biggest groups in turn, so the
    // sides keep a good mix of bees.
    while need > 0 {
        let mut candidates: Vec<String> =
            remaining.iter().filter(|(_, c)| **c >= 2).map(|(n, _)| n.clone()).collect();
        candidates.sort_by_key(|n| (std::cmp::Reverse(remaining[n]), rank(n)));
        if candidates.is_empty() {
            return Err("Couldn't fill the middle column.".into());
        }
        for n in candidates {
            if need == 0 {
                break;
            }
            if remaining[&n] >= 2 {
                center.push(n.clone());
                center.push(n.clone());
                *remaining.get_mut(&n).unwrap() -= 2;
                need -= 2;
            }
        }
    }
    center.sort_by_key(|n| rank(n));

    // Step 3: everything left is even, so half goes on the left side (and
    // the other half will mirror it). Same bees stay together, rarest first.
    let mut names: Vec<String> = remaining.keys().cloned().collect();
    names.sort_by_key(|n| (rank(n).0, std::cmp::Reverse(remaining[n]), n.clone()));
    let mut half: Vec<String> = Vec::new();
    for n in &names {
        for _ in 0..remaining[n] / 2 {
            half.push(n.clone());
        }
    }
    if opts.fill == Fill::Spread {
        half = interleave(&half);
    }

    // Step 4: put each left-side bee in its cell and copy it to the mirror
    // cell on the right, then fill in the middle column.
    let mut grid = vec![vec![String::new(); rows]; cols];
    for (bee, cell) in half.iter().zip(side_positions(opts)) {
        grid[cell.col][cell.row] = bee.clone();
        grid[cols - 1 - cell.col][cell.row] = bee.clone();
    }
    for (row, bee) in place_middle(center, opts) {
        grid[MID][row] = bee;
    }
    Ok(grid)
}

/// The rows in the order they get filled, for the chosen "Rarest bees" option.
fn row_order(order: Order) -> Vec<usize> {
    let mut v: Vec<usize> = (0..ROWS).collect();
    match order {
        Order::Top => {}
        Order::Bottom => v.reverse(),
        Order::Middle | Order::Core => {
            // middle row first, then moving outwards
            let mid = ROWS / 2;
            v.sort_by_key(|&r| (r.abs_diff(mid), r));
        }
    }
    v
}

/// Where a cell really sits on the honeycomb (used to measure distances).
/// Every other column is half a cell higher.
fn cell_xy(col: usize, row: usize) -> (f32, f32) {
    let h = 3f32.sqrt();
    (col as f32 * 1.5, row as f32 * h - if col % 2 == 1 { h / 2.0 } else { 0.0 })
}

/// The left-side cells in the order they get filled. Column 0 is the outer
/// edge; the right side is filled by mirroring these.
fn side_positions(opts: LayoutOptions) -> Vec<Cell> {
    let rows_in_order = row_order(opts.order);
    let base: Vec<Cell> = if opts.order == Order::Core {
        // Core: the cells nearest the centre of the hive come first.
        let (cx, cy) = cell_xy(MID, ROWS / 2);
        let mut cells: Vec<Cell> =
            (0..MID).flat_map(|col| (0..ROWS).map(move |row| Cell { col, row })).collect();
        cells.sort_by(|a, b| {
            let d = |c: &Cell| {
                let (x, y) = cell_xy(c.col, c.row);
                (x - cx).powi(2) + (y - cy).powi(2)
            };
            d(a).total_cmp(&d(b)).then(a.row.cmp(&b.row)).then(b.col.cmp(&a.col))
        });
        cells
    } else if opts.fill == Fill::Columns {
        // Columns: go down the inner column first, then the outer one.
        (0..MID).rev().flat_map(|col| rows_in_order.iter().map(move |&row| Cell { col, row })).collect()
    } else {
        // Rows: go across each row, one row after another.
        rows_in_order.iter().flat_map(|&row| (0..MID).map(move |col| Cell { col, row })).collect()
    };
    if opts.fill == Fill::Checker {
        // Checker: fill every other cell first, then go back for the gaps.
        let (a, b): (Vec<Cell>, Vec<Cell>) = base.into_iter().partition(|c| (c.col + c.row) % 2 == 0);
        a.into_iter().chain(b).collect()
    } else {
        base
    }
}

/// Decides which row each middle-column bee goes in. `center` arrives
/// sorted rarest first. Returns (row, bee) pairs.
fn place_middle(center: Vec<String>, opts: LayoutOptions) -> Vec<(usize, String)> {
    let mid = ROWS / 2;
    match opts.middle {
        MiddleCol::Sorted => {
            // Same idea as the sides: rarest bees fill the first rows.
            let seq = if opts.fill == Fill::Spread { interleave(&center) } else { center };
            let mut rows = row_order(opts.order);
            if opts.fill == Fill::Checker {
                let (a, b): (Vec<usize>, Vec<usize>) = rows.into_iter().partition(|r| (MID + r) % 2 == 0);
                rows = a.into_iter().chain(b).collect();
            }
            rows.into_iter().zip(seq).collect()
        }
        MiddleCol::Mirrored => {
            // Each pair goes the same distance above and below the middle
            // row, so the column looks the same from top and bottom. Single
            // bees (from odd counts) take the rows closest to the middle.
            let mut kinds: Vec<(String, usize)> = Vec::new();
            for n in &center {
                match kinds.iter_mut().find(|(k, _)| k == n) {
                    Some(k) => k.1 += 1,
                    None => kinds.push((n.clone(), 1)),
                }
            }
            // split each kind into pairs and a possible leftover single
            let mut pairs: Vec<String> = Vec::new();
            let mut singles: VecDeque<String> = VecDeque::new();
            for (k, n) in &kinds {
                for _ in 0..n / 2 {
                    pairs.push(k.clone());
                }
                if n % 2 == 1 {
                    singles.push_back(k.clone());
                }
            }
            if opts.fill == Fill::Spread {
                pairs = interleave(&pairs);
            }
            // slots: (row above, row below), starting next to the middle row
            let mut slots: VecDeque<(usize, usize)> = (1..=mid).map(|d| (mid - d, mid + d)).collect();
            let mut lone: VecDeque<usize> = VecDeque::from([mid]);
            let mut out = Vec::new();
            // Singles: first the middle row, then one row of the nearest free
            // slot (its partner row is kept for the next single).
            while let Some(s) = singles.pop_front() {
                if let Some(r) = lone.pop_front() {
                    out.push((r, s));
                } else if let Some((a, b)) = slots.pop_front() {
                    out.push((a, s));
                    lone.push_back(b);
                }
            }
            // Pairs: rarest at the ends for Top/Bottom, next to the middle otherwise.
            if matches!(opts.order, Order::Top | Order::Bottom) {
                slots = slots.into_iter().rev().collect();
            }
            let mut pairs = pairs.into_iter();
            for (a, b) in slots {
                if let Some(k) = pairs.next() {
                    out.push((a, k.clone()));
                    out.push((b, k));
                }
            }
            // Just in case anything is left over, put it in any free row.
            // (This shouldn't happen, since the column is always full.)
            let used: HashSet<usize> = out.iter().map(|(r, _)| *r).collect();
            let mut free = (0..ROWS).filter(|r| !used.contains(r));
            for k in pairs {
                for _ in 0..2 {
                    if let Some(r) = free.next() {
                        out.push((r, k.clone()));
                    }
                }
            }
            out
        }
    }
}

/// Mixes bee types for the Spread option: takes one of each kind in turn
/// (A B C A B C ...) instead of all the A's together. Empty slots stay at the end.
fn interleave(list: &[String]) -> Vec<String> {
    // count each kind, keeping the order they first appear in
    let mut kinds: Vec<(String, usize)> = Vec::new();
    let mut empties = 0;
    for n in list {
        if n == EMPTY {
            empties += 1;
        } else if let Some(k) = kinds.iter_mut().find(|(k, _)| k == n) {
            k.1 += 1;
        } else {
            kinds.push((n.clone(), 1));
        }
    }
    // take one of each kind per round until they all run out
    let mut out = Vec::with_capacity(list.len());
    while kinds.iter().any(|(_, c)| *c > 0) {
        for (n, c) in kinds.iter_mut() {
            if *c > 0 {
                out.push(n.clone());
                *c -= 1;
            }
        }
    }
    out.extend(std::iter::repeat(EMPTY.to_string()).take(empties));
    out
}

// ---------------------------------------------------------------------------
// Manual edits: swaps and pins you make by clicking the preview.
// They're applied on top of the hive the app builds.
// ---------------------------------------------------------------------------

/// A cell in the hive. For mirrored edits it's always stored on the left
/// half or in the middle column, and it also stands for its mirror cell on
/// the right. For free edits it's the exact cell you clicked.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cell {
    pub col: usize,
    pub row: usize,
}

impl Cell {
    /// A cell for a mirrored edit: right-side cells are flipped to the left.
    pub fn new(col: usize, row: usize) -> Cell {
        Cell { col: col.min(COLS - 1 - col), row }
    }
    /// The exact cell, for a free edit.
    pub fn raw(col: usize, row: usize) -> Cell {
        Cell { col, row }
    }
    /// Is it in the middle column?
    pub fn in_middle(self) -> bool {
        self.col == MID
    }
    /// The cells an edit here actually changes: just this one for a free
    /// edit, or this one plus its mirror for a mirrored edit (middle-column
    /// cells are their own mirror).
    pub fn covers(self, mirrored: bool) -> Vec<(usize, usize)> {
        if !mirrored {
            return vec![(self.col, self.row)];
        }
        let c = Cell::new(self.col, self.row);
        if c.in_middle() {
            vec![(c.col, c.row)]
        } else {
            vec![(c.col, c.row), (COLS - 1 - c.col, c.row)]
        }
    }
}

/// Two cells you swapped by hand. If `mirrored`, their mirror cells swap too.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Swap {
    pub a: Cell,
    pub b: Cell,
    pub mirrored: bool,
}

/// A bee you pinned to a cell so it stays there. If `mirrored`, its
/// mirror cell is pinned too.
#[derive(Clone, PartialEq, Debug)]
pub struct Pin {
    pub cell: Cell,
    pub bee: String,
    pub mirrored: bool,
}

/// Swaps the bees in two cells. Mirrored: the mirror cells swap as well, and
/// a middle cell can only swap with another middle cell (otherwise nothing
/// happens). Free: any two cells.
fn swap_cells(grid: &mut Grid, a: Cell, b: Cell, mirrored: bool) {
    if mirrored {
        let (a, b) = (Cell::new(a.col, a.row), Cell::new(b.col, b.row));
        if a.in_middle() != b.in_middle() || a == b {
            return;
        }
        for ((ac, ar), (bc, br)) in a.covers(true).into_iter().zip(b.covers(true)) {
            let tmp = grid[ac][ar].clone();
            grid[ac][ar] = grid[bc][br].clone();
            grid[bc][br] = tmp;
        }
    } else if a != b {
        let tmp = grid[a.col][a.row].clone();
        grid[a.col][a.row] = grid[b.col][b.row].clone();
        grid[b.col][b.row] = tmp;
    }
}

/// True if the left half is still an exact mirror of the right half.
pub fn is_mirrored(grid: &Grid) -> bool {
    (0..COLS / 2).all(|c| grid[c] == grid[COLS - 1 - c])
}

/// Applies your edits to a freshly built hive. First the swaps, in the
/// order you made them. Then each pin: if its cell doesn't already hold the
/// pinned bee, we swap in the nearest one that isn't pinned itself.
/// Returns a message for each pin that can't be satisfied.
pub fn apply_edits(grid: &mut Grid, swaps: &[Swap], pins: &[Pin]) -> Vec<String> {
    for s in swaps {
        swap_cells(grid, s.a, s.b, s.mirrored);
    }
    // all cells held by a pin; we never take a bee from one of these
    let covered: HashSet<(usize, usize)> = pins.iter().flat_map(|p| p.cell.covers(p.mirrored)).collect();
    let mut notes = Vec::new();
    for pin in pins {
        let p = if pin.mirrored { Cell::new(pin.cell.col, pin.cell.row) } else { pin.cell };
        // does this cell (and its mirror, if mirrored) hold the pinned bee?
        let holds = |grid: &Grid, c: Cell| c.covers(pin.mirrored).iter().all(|&(x, y)| grid[x][y] == pin.bee);
        if holds(grid, p) {
            continue; // already in place
        }
        // Where to look for the bee: mirrored pins can only trade with the
        // same kind of cell (side or middle); free pins can use any cell.
        let candidates: Vec<Cell> = if pin.mirrored {
            let cols: Vec<usize> = if p.in_middle() { vec![MID] } else { (0..MID).collect() };
            cols.iter().flat_map(|&col| (0..ROWS).map(move |row| Cell { col, row })).collect()
        } else {
            (0..COLS).flat_map(|col| (0..ROWS).map(move |row| Cell { col, row })).collect()
        };
        // pick the closest cell with the right bee that isn't pinned
        let best = candidates
            .into_iter()
            .filter(|c| *c != p && holds(grid, *c))
            .filter(|c| c.covers(pin.mirrored).iter().all(|xy| !covered.contains(xy)))
            .min_by_key(|c| c.col.abs_diff(p.col).pow(2) + c.row.abs_diff(p.row).pow(2));
        match best {
            Some(q) => swap_cells(grid, p, q, pin.mirrored),
            None => {
                // no such bee available: tell the user why
                let place = if !pin.mirrored {
                    "there"
                } else if p.in_middle() {
                    "in the middle column"
                } else {
                    "on the sides"
                };
                notes.push(format!("Pinned {} can't go {place} with the current counts.", pin.bee));
            }
        }
    }
    notes
}

// Automatic checks, run with `cargo test`.
#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny random number generator that gives the same numbers every
    /// run, so a failing test can be repeated.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }

    // Counts how many of each bee are in the hive.
    fn tally(grid: &Grid) -> BTreeMap<String, u32> {
        let mut placed: BTreeMap<String, u32> = BTreeMap::new();
        for n in grid.iter().flatten().filter(|n| n.as_str() != EMPTY) {
            *placed.entry(n.clone()).or_default() += 1;
        }
        placed
    }

    // A random cell anywhere in the hive.
    fn rnd_cell(rng: &mut Lcg) -> Cell {
        Cell::raw(rng.next(COLS as u64) as usize, rng.next(ROWS as u64) as usize)
    }

    // Tries thousands of random hives with every layout option, plus random
    // swaps and pins, and checks that no bee ever goes missing or gets
    // duplicated, and that the hive stays symmetrical when it should.
    #[test]
    fn every_option_and_edit_keeps_counts_and_symmetry() {
        let all: Vec<String> = catalog().groups.iter().flat_map(|(_, n)| n.iter().cloned()).collect();
        let mut rng = Lcg(7);
        let mut checked = 0;
        for _ in 0..1500 {
            // random bee counts
            let mut counts = BTreeMap::new();
            for _ in 0..1 + rng.next(14) {
                let bee = all[rng.next(all.len() as u64) as usize].clone();
                counts.insert(bee, rng.next(10) as u32);
            }
            let wanted: BTreeMap<String, u32> =
                counts.iter().filter(|(_, v)| **v > 0).map(|(k, v)| (k.clone(), *v)).collect();
            for order in Order::ALL {
                for fill in Fill::ALL {
                    for middle in MiddleCol::ALL {
                        let Ok(grid) = plan_hive(&counts, LayoutOptions { order, fill, middle }) else { continue };
                        assert!(is_mirrored(&grid), "not mirrored");
                        assert_eq!(tally(&grid), wanted, "bees lost or added");
                        assert!(grid.iter().flatten().all(|n| !n.is_empty()), "cell left blank");

                        // Random edits. First only mirrored ones (hive must
                        // stay symmetrical), then mirrored and free mixed
                        // (it may not). Either way no bee can be lost.
                        for free_too in [false, true] {
                            let mut g = grid.clone();
                            let mirrored = |rng: &mut Lcg| !free_too || rng.next(2) == 0;
                            let mut swaps = Vec::new();
                            for _ in 0..rng.next(4) {
                                let m = mirrored(&mut rng);
                                swaps.push(Swap { a: rnd_cell(&mut rng), b: rnd_cell(&mut rng), mirrored: m });
                            }
                            let mut pins = Vec::new();
                            for _ in 0..rng.next(3) {
                                let m = mirrored(&mut rng);
                                let bee = all[rng.next(all.len() as u64) as usize].clone();
                                pins.push(Pin { cell: rnd_cell(&mut rng), bee, mirrored: m });
                            }
                            apply_edits(&mut g, &swaps, &pins);
                            if !free_too {
                                assert!(is_mirrored(&g), "mirrored edits broke the mirror");
                            }
                            assert_eq!(tally(&g), wanted, "edits lost or added bees");
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 1000);
    }

    // Checks that a pin or a swap only changes the cells it should.
    #[test]
    fn pin_moves_the_bee_and_others_stay() {
        let counts: BTreeMap<String, u32> =
            [("Leviathan", 16), ("Royal", 3), ("Gardener", 10)].iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let base = plan_hive(&counts, LayoutOptions::default()).unwrap();
        // how many cells differ from the original hive
        let changed = |g: &Grid| (0..COLS).flat_map(|c| (0..ROWS).map(move |r| (c, r))).filter(|&(c, r)| g[c][r] != base[c][r]).count();

        // Mirrored pin: the cell and its mirror get Royal, and the pair
        // that had Royal gets their old bee: 4 cells change.
        let mut grid = base.clone();
        let notes = apply_edits(&mut grid, &[], &[Pin { cell: Cell::new(0, 10), bee: "Royal".into(), mirrored: true }]);
        assert!(notes.is_empty());
        assert_eq!((grid[0][10].as_str(), grid[4][10].as_str()), ("Royal", "Royal"));
        assert_eq!(changed(&grid), 4);

        // Free swap: exactly two cells change.
        let mut grid = base.clone();
        let swap = Swap { a: Cell::raw(0, 0), b: Cell::raw(2, 10), mirrored: false };
        apply_edits(&mut grid, &[swap], &[]);
        assert_eq!(changed(&grid), 2);
        assert_eq!(grid[0][0], base[2][10]);
    }
}

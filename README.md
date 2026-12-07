# 🐝 Hive Planner

Turn your bee counts into a **symmetrical hive**. Enter how
many of each bee you own, pick a layout style, and copy or save the result
as a picture.

![Hive Planner](docs/screenshot.png)

## Features

- **Bee cards with pictures.** Use `+` / `−` (hold to count fast), or click
  the number and type it.
- **Never over 55.** The total can't go past the hive's 55 slots.
- **Always symmetrical.** The left and right sides mirror each other. Bees
  with an odd count put their extra bee in the middle column.
- **Layout styles.** Choose where the rarest bees go and how bees are grouped.
- **Swap and pin.** Click two cells to swap them, or right-click a cell to
  pin a bee in place.
- **Free mode.** Rearrange single cells by hand when you don't want symmetry.
- **Up to 6 hives**, saved as tabs (main hive, farming hive, dream hive…).
- **Copy or Save PNG**, at full resolution.
- **Easy to update.** Add new bees by editing `bees.json`.
- Everything saves automatically. The window remembers its size and position.

## Download

Grab `Hive Planner.exe` from the [Releases](../../releases) page. Put it in
a folder with `bees.json` and run it. Nothing needs to be installed.

> Windows may show **"Windows protected your PC"** because the app isn't
> signed. Click **More info → Run anyway**.

## How to use it

1. Set how many of each bee you have on the cards on the left.
2. The hive builds itself on the right. Change its style with the options
   above the preview.
3. Click two cells to **swap** them. Right-click a cell to **pin** the bee
   there, and right-click it again to unpin it.
4. Set **Swaps & pins** to **Free** to move single cells without keeping
   the hive symmetrical.
5. Click **Copy** to paste the picture anywhere with Ctrl+V, or click **Save PNG**.

Use the `+` tab to add another hive. Double-click a tab to rename it, or
right-click it to rename, duplicate or delete it.

### Layout options

| Option | Choices |
| --- | --- |
| **Rarest bees** | **Top**, **Bottom**, **Middle** (middle rows) or **Core** (rings around the centre) |
| **Fill** | **Rows** (same bees side by side), **Columns** (stacked down a column), **Spread** (bee types take turns) or **Checker** (rarest bees on every other cell) |
| **Middle column** | **Sorted**, or **Mirrored** (reads the same from top and bottom) |
| **Swaps & pins** | **Mirrored** (edits also change the mirror cell) or **Free** (edits change only the cell you click) |

Swaps and pins stay in place when you change counts or options. **Reset**
under the preview clears them.

## Files next to the program

| File | What it is |
| --- | --- |
| `bees.json` | The bee list (optional; there's a built-in one) |
| `hive_counts.json` | Your hives and settings, created on first use |
| `bee_images/` | Optional extra or replacement bee pictures |

## Building from source

You need [Rust](https://rustup.rs) 1.85 or newer.

```sh
git clone <this repo>
cd hive_planner
cargo run --release
```

The program ends up in `target/release/`. Fonts and bee pictures are built
into it. It works on Windows, macOS and Linux.

`cargo test` checks thousands of random hives with every layout option,
swap and pin, and confirms that no bee is ever lost or duplicated and that
mirrored hives stay symmetrical.

### Code layout

| File | What it does |
| --- | --- |
| `src/main.rs` | The window: bee cards, hive tabs, options and the clickable preview |
| `src/data.rs` | Bee list, layout options and the code that places the bees |
| `src/render.rs` | Draws the hive picture (preview and PNG) |
| `src/settings.rs` | Saves and loads `hive_counts.json` |
| `src/assets.rs` | Built-in fonts and bee pictures |
| `build.rs`, `icon.rc` | Put the app icon in the Windows `.exe` |

Built with [egui](https://github.com/emilk/egui) for the window and
[tiny-skia](https://github.com/RazrFalcon/tiny-skia) for the hive picture.

## Credits

- Font: [Poppins](https://fonts.google.com/specimen/Poppins), under the SIL
  Open Font License (`assets/fonts/OFL.txt`).
- Bee pictures come from the game and belong to its creators. This is a fan
  project and isn't affiliated with Roblox or the game's developers.

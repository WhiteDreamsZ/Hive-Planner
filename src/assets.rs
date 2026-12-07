//! Fonts and bee pictures. They're all packed inside the program, so it runs on
//! its own. You can replace any bee picture by putting a PNG with the same name
//! in a `bee_images` folder next to the program (e.g. bee_images/Mecha.png).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

// The three Poppins font weights the app uses.
pub const FONT_REGULAR: &[u8] = include_bytes!("../assets/fonts/Poppins-Regular.ttf");
pub const FONT_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Poppins-Medium.ttf");
pub const FONT_BOLD: &[u8] = include_bytes!("../assets/fonts/Poppins-Bold.ttf");

// Turns a list of bee names into (name, PNG file contents) pairs,
// reading each picture from assets/bee_images/ at compile time.
macro_rules! embedded_bees {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../assets/bee_images/", $name, ".png")) as &[u8])),*]
    };
}

// Every bee that comes with a built-in picture.
static BEE_PNGS: &[(&str, &[u8])] = embedded_bees!(
    "Bomber", "Calcite", "Cobalt", "Crimsite", "Florist", "Hasty", "Magnetic",
    "Fire", "Frosty", "Nimbus", "Snowman", "Wraith",
    "Cometic", "Dragon", "Gardener", "Taro", "Tsunami", "Volcanic",
    "Crystal", "Eclipse", "Ember", "Hydra", "Mirror", "Nebula",
    "Cybernetic", "Infernal", "Leviathan", "Mecha", "Royal", "Techno",
    "Celestial", "Gummy",
);

/// The folder the program is in. The save file, bees.json and the optional
/// bee_images folder all live here.
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Gets a bee's picture. A file in bee_images/ wins over the built-in picture.
/// Returns None for bees that have no picture at all.
pub fn bee_image(name: &str) -> Option<image::RgbaImage> {
    // Remember pictures we've already loaded so we don't decode them again.
    static CACHE: OnceLock<Mutex<HashMap<String, Option<image::RgbaImage>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.lock().unwrap().get(name) {
        return found.clone();
    }
    // Try the bee_images folder first, then the built-in picture.
    let from_folder = image::open(app_dir().join("bee_images").join(format!("{name}.png")))
        .ok()
        .map(|i| i.to_rgba8());
    let img = from_folder.or_else(|| {
        BEE_PNGS
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, bytes)| image::load_from_memory(bytes).ok())
            .map(|i| i.to_rgba8())
    });
    cache.lock().unwrap().insert(name.to_string(), img.clone());
    img
}

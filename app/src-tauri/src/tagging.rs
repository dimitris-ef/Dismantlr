//! Model categories and AI-made tags.
//!
//! Every model gets a category guessed from its name and size, which works with no setup. AI tagging
//! (the app with a Claude API key, or Claude in chat through the MCP server) stores a better category,
//! tags and a one-line description in `<library>/ai_tags.json`, which win over the guess.

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;

/// (id, label) for every category, in the order the sidebar shows them.
pub const CATEGORIES: &[(&str, &str)] = &[
    ("building", "Building pieces"),
    ("furniture", "Furniture"),
    ("lighting", "Lighting"),
    ("nature", "Nature"),
    ("decoration", "Decoration"),
    ("electronics", "Electronics"),
    ("vehicle", "Vehicles"),
    ("prop", "Other props"),
];

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct AiInfo {
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub description: String,
}

pub fn read(settings: &Settings) -> BTreeMap<String, AiInfo> {
    fs::read_to_string(settings.library_dir.join("ai_tags.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Merges new AI results into `ai_tags.json`, keyed by model id. Unknown categories become "prop".
pub fn save(settings: &Settings, updates: BTreeMap<String, AiInfo>) -> io::Result<()> {
    let mut all = read(settings);
    for (id, mut info) in updates {
        info.category = info.category.trim().to_lowercase();
        if !is_category(&info.category) {
            info.category = "prop".into();
        }
        info.tags = info.tags.iter().map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
        info.tags.sort();
        info.tags.dedup();
        all.insert(id, info);
    }
    let json = serde_json::to_string_pretty(&all).map_err(io::Error::other)?;
    fs::write(settings.library_dir.join("ai_tags.json"), json)
}

pub fn is_category(id: &str) -> bool {
    CATEGORIES.iter().any(|(c, _)| *c == id)
}

/// Words in names that point to a category; checked in this order, so "kitchen_cupboard" is furniture
/// and "ceiling_lamp" is lighting.
const KEYWORDS: &[(&str, &[&str])] = &[
    ("lighting", &["lamp", "lamps", "light", "lights", "chandelier", "lantern", "sconce", "bulb", "spotlight", "torch"]),
    ("vehicle", &["car", "truck", "van", "bus", "bike", "bicycle", "motorcycle", "vehicle", "boat", "forklift"]),
    ("electronics", &["monitor", "keyboard", "mouse", "computer", "laptop", "tv", "phone", "radio", "speaker", "printer", "screen", "server"]),
    ("nature", &["plant", "plants", "tree", "bush", "grass", "flower", "flowers", "leaf", "leaves", "fern", "ivy", "rock", "rocks", "stone", "cliff", "moss", "branch", "log", "stump"]),
    ("furniture", &["chair", "sofa", "armchair", "couch", "table", "desk", "bed", "cabinet", "shelf", "shelves", "drawer", "bench", "stool", "wardrobe", "cupboard", "counter", "ottoman", "dresser", "bookcase", "kitchen", "sink"]),
    ("decoration", &["vase", "book", "books", "picture", "painting", "poster", "cup", "mug", "plate", "decor", "pillow", "cushion", "curtain", "blinds", "rug", "carpet", "clock", "frame", "statue", "bottle"]),
    ("building", &["wall", "walls", "floor", "ceiling", "door", "doors", "window", "stairs", "stair", "roof", "column", "pillar", "beam", "railing", "partition", "trim", "tile", "road", "sidewalk", "curb", "street", "corner", "facade", "arch", "plank", "panel", "mss"]),
];

/// A category from the words in a model's name, or from its shape: big and flat or thin pieces are
/// usually walls, floors and other building parts.
pub fn guess_category(words: &[String], size_cm: [f64; 3]) -> &'static str {
    for (category, keywords) in KEYWORDS {
        if words.iter().any(|w| keywords.contains(&w.as_str())) {
            return category;
        }
    }
    let mut sides = size_cm;
    sides.sort_by(|a, b| a.total_cmp(b));
    if sides[2] >= 250.0 && sides[0] <= 40.0 {
        return "building";
    }
    "prop"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn guesses_from_names_then_shape() {
        assert_eq!(guess_category(&w(&["ceiling", "lamp"]), [100.0, 10.0, 130.0]), "lighting");
        assert_eq!(guess_category(&w(&["kitchen", "cupboard"]), [60.0, 60.0, 90.0]), "furniture");
        assert_eq!(guess_category(&w(&["plant"]), [40.0, 40.0, 90.0]), "nature");
        assert_eq!(guess_category(&w(&["thing"]), [300.0, 20.0, 350.0]), "building");
        assert_eq!(guess_category(&w(&["thing"]), [40.0, 40.0, 40.0]), "prop");
    }
}

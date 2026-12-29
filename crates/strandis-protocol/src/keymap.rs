//! Embedded v1 key map: W3C `code` strings to Windows virtual-key codes.

use crate::json::{field, JsonValue};
use std::sync::OnceLock;

const KEYMAP_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../protocol/keymap.json"
));

/// Windows virtual-key mapping for one key `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VkKey {
    pub vk: u16,
    pub extended: bool,
}

struct KeyEntry {
    code: &'static str,
    key: VkKey,
}

fn load_entries() -> Vec<KeyEntry> {
    parse_keymap(KEYMAP_JSON)
        .unwrap_or_else(|error| panic!("invalid embedded protocol/keymap.json: {error}"))
}

fn parse_keymap(source: &str) -> Result<Vec<KeyEntry>, String> {
    let root = crate::json::parse_object(source.as_bytes())?;
    let keys = match field(&root, "keys") {
        Some(JsonValue::Array(items)) => items,
        _ => return Err("keymap `keys` must be an array".to_string()),
    };
    let mut out = Vec::with_capacity(keys.len());
    for item in keys {
        let obj = item
            .as_object()
            .ok_or_else(|| "keymap entry must be an object".to_string())?;
        let code = match field(obj, "code") {
            Some(JsonValue::Str(text)) => text.as_str(),
            _ => return Err("keymap entry `code` must be a string".to_string()),
        };
        // All key codes are ASCII identifiers stored in the static JSON.
        let code: &'static str = Box::leak(code.to_string().into_boxed_str());
        let vk = match field(obj, "vk") {
            Some(JsonValue::Int(value)) if (0..=255).contains(value) => *value as u16,
            _ => return Err("keymap entry `vk` must be 0..=255".to_string()),
        };
        let extended = match field(obj, "extended") {
            Some(JsonValue::Bool(value)) => *value,
            _ => return Err("keymap entry `extended` must be a boolean".to_string()),
        };
        out.push(KeyEntry {
            code,
            key: VkKey { vk, extended },
        });
    }
    Ok(out)
}

fn entries() -> &'static [KeyEntry] {
    static ENTRIES: OnceLock<Vec<KeyEntry>> = OnceLock::new();
    ENTRIES.get_or_init(load_entries).as_slice()
}

/// Looks up the virtual-key mapping for a W3C key `code`.
pub fn key_to_vk(code: &str) -> Option<VkKey> {
    entries()
        .iter()
        .find(|entry| entry.code == code)
        .map(|entry| entry.key)
}

/// Lists all supported v1 key codes in embedded keymap order.
pub fn key_codes() -> Vec<&'static str> {
    entries().iter().map(|entry| entry.code).collect()
}

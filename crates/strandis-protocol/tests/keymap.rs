mod common;

use common::{text, u64_of};
use serde_json::Value;
use strandis_protocol::{key_codes, key_to_vk, VkKey};

fn keymap_fixture() -> Value {
    let path = format!("{}/../../protocol/keymap.json", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read {path}: {error}"));
    serde_json::from_str(&source).expect("valid keymap fixture")
}
#[test]
fn embedded_keymap_matches_every_golden_entry() {
    let fixture_value = keymap_fixture();
    let keys = fixture_value["keys"].as_array().expect("keys array");
    assert_eq!(keys.len(), 87);
    assert_eq!(u64_of(&fixture_value, "count") as usize, keys.len());
    assert_eq!(u64_of(&fixture_value, "version"), 1);
    assert_eq!(u64_of(&fixture_value, "protocolVersion"), 1);

    let codes = key_codes();
    assert_eq!(codes.len(), 87);
    for (index, entry) in keys.iter().enumerate() {
        let code = text(entry, "code");
        let expected = VkKey {
            vk: u64_of(entry, "vk") as u16,
            extended: entry["extended"].as_bool().expect("extended is bool"),
        };
        assert_eq!(key_to_vk(code), Some(expected), "{code}");
        assert_eq!(codes[index], code, "key_codes order at {index}");
    }
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), codes.len());
}

#[test]
fn pause_and_printscreen_special_cases_are_encoded() {
    assert_eq!(
        key_to_vk("Pause"),
        Some(VkKey {
            vk: 19,
            extended: false
        })
    );
    assert_eq!(
        key_to_vk("PrintScreen"),
        Some(VkKey {
            vk: 44,
            extended: true
        })
    );
    assert_eq!(
        key_to_vk("KeyA"),
        Some(VkKey {
            vk: 65,
            extended: false
        })
    );
    assert_eq!(key_to_vk("NumpadEnter"), key_to_vk("NumpadEnter"));
    assert_eq!(key_to_vk("FutureKey"), None);
    assert_eq!(key_to_vk("keya"), None);
    assert_eq!(key_to_vk(""), None);
}

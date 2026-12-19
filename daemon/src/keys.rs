//! Key name -> uinput Key mapping. US layout, v1.

use std::collections::HashMap;
use std::sync::OnceLock;
use uinput::event::keyboard::Key;

fn table() -> &'static HashMap<&'static str, (Key, bool)> {
    static T: OnceLock<HashMap<&'static str, (Key, bool)>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m: HashMap<&str, (Key, bool)> = HashMap::new();
        let letters = [
            ("a", Key::A), ("b", Key::B), ("c", Key::C), ("d", Key::D), ("e", Key::E),
            ("f", Key::F), ("g", Key::G), ("h", Key::H), ("i", Key::I), ("j", Key::J),
            ("k", Key::K), ("l", Key::L), ("m", Key::M), ("n", Key::N), ("o", Key::O),
            ("p", Key::P), ("q", Key::Q), ("r", Key::R), ("s", Key::S), ("t", Key::T),
            ("u", Key::U), ("v", Key::V), ("w", Key::W), ("x", Key::X), ("y", Key::Y),
            ("z", Key::Z),
        ];
        for &(name, k) in &letters {
            m.insert(name, (k, false));
        }
        let digits = [
            ("1", Key::_1), ("2", Key::_2), ("3", Key::_3), ("4", Key::_4), ("5", Key::_5),
            ("6", Key::_6), ("7", Key::_7), ("8", Key::_8), ("9", Key::_9), ("0", Key::_0),
        ];
        for &(name, k) in &digits {
            m.insert(name, (k, false));
        }
        m.insert("enter", (Key::Enter, false));
        m.insert("esc", (Key::Esc, false));
        m.insert("space", (Key::Space, false));
        m.insert("tab", (Key::Tab, false));
        m.insert("backspace", (Key::BackSpace, false));
        m.insert("shift", (Key::LeftShift, false));
        m.insert("ctrl", (Key::LeftControl, false));
        m.insert("alt", (Key::LeftAlt, false));
        m.insert("up", (Key::Up, false));
        m.insert("down", (Key::Down, false));
        m.insert("left", (Key::Left, false));
        m.insert("right", (Key::Right, false));
        m.insert("super", (Key::LeftMeta, false));
        m.insert("meta", (Key::LeftMeta, false));
        m
    })
}

/// Named key -> (uinput key, needs_shift)
pub fn lookup(name: &str) -> Option<(Key, bool)> {
    table().get(name).copied()
}

/// All keys the device must advertise at creation time.
pub fn all_keys() -> Vec<Key> {
    let mut v: Vec<Key> = table().values().map(|&(k, _)| k).collect();
    v.push(Key::LeftShift);
    v.sort_by_key(|k| format!("{:?}", k));
    v.dedup();
    v
}

/// Map one character to (key, shift). None for unmappable chars.
pub fn char_to_key(c: char) -> Option<(Key, bool)> {
    match c {
        'a'..='z' => lookup(&c.to_string()),
        'A'..='Z' => lookup(&c.to_lowercase().to_string()).map(|(k, _)| (k, true)),
        '0'..='9' => lookup(&c.to_string()),
        ' ' => Some((Key::Space, false)),
        '\n' | '\t' => Some((Key::Enter, false)),
        '-' => Some((Key::Minus, false)),
        '=' => Some((Key::Equal, false)),
        '[' => Some((Key::LeftBrace, false)),
        ']' => Some((Key::RightBrace, false)),
        ';' => Some((Key::SemiColon, false)),
        '\'' => Some((Key::Apostrophe, false)),
        '`' => Some((Key::Grave, false)),
        '\\' => Some((Key::BackSlash, false)),
        ',' => Some((Key::Comma, false)),
        '.' => Some((Key::Dot, false)),
        '/' => Some((Key::Slash, false)),
        _ => None,
    }
}
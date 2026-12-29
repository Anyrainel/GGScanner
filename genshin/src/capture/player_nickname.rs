//! PlayerDataNotify and PropValue, AstaPS a49f51aa6f2787ffbc25cee46801b70dee860d23.
//! Outer tags rotate. Require a player property map, server clock, and exactly
//! one text field. This optional label never participates in UID verification.
use auto_artifactarium::r#gen::protos::Unk;
use protobuf::{Message, UnknownValueRef};
use std::collections::{HashMap, HashSet};

fn property_key(bytes: &[u8]) -> Option<u64> {
    let entry = Unk::parse_from_bytes(bytes).ok()?;
    let mut key = None;
    let mut value = None;
    for (tag, field) in entry.unknown_fields().iter() {
        match (tag, field) {
            (1, UnknownValueRef::Varint(k)) if key.is_none() => key = Some(k),
            (2, UnknownValueRef::LengthDelimited(v)) if value.is_none() => value = Some(v),
            _ => return None,
        }
    }
    let key = key?;
    let prop = Unk::parse_from_bytes(value?).ok()?;
    let mut kind = None;
    for (tag, field) in prop.unknown_fields().iter() {
        match (tag, field) {
            (1, UnknownValueRef::Varint(k)) if kind.is_none() => kind = Some(k),
            (2 | 4, UnknownValueRef::Varint(_)) | (3, UnknownValueRef::Fixed32(_)) => {},
            _ => return None,
        }
    }
    (kind == Some(key)).then_some(key)
}

pub(super) fn read(data: &[u8]) -> Option<String> {
    if !(40..=32768).contains(&data.len()) {
        return None;
    }
    let packet = Unk::parse_from_bytes(data).ok()?;
    let mut scalars = HashSet::new();
    let mut clock = false;
    let mut strings = HashMap::<_, Vec<_>>::new();
    for (tag, field) in packet.unknown_fields().iter() {
        match field {
            UnknownValueRef::Varint(n) if scalars.insert(tag) && scalars.len() <= 3 => match n {
                1_500_000_000..=4_100_000_000 | 1_500_000_000_000..=4_100_000_000_000 if !clock => {
                    clock = true
                },
                0..=65535 => {},
                _ => return None,
            },
            UnknownValueRef::LengthDelimited(b) => strings.entry(tag).or_default().push(b),
            _ => return None,
        }
    }
    if !clock || strings.len() != 2 || strings.keys().any(|tag| scalars.contains(tag)) {
        return None;
    }
    let props = strings.values().find(|v| v.len() >= 3)?;
    let mut keys = HashSet::new();
    for prop in props {
        if !keys.insert(property_key(prop)?) {
            return None;
        }
    }
    // Player level, experience and Mora distinguish this from generic maps.
    if ![10013, 10014, 10016].iter().all(|id| keys.contains(id)) {
        return None;
    }
    let bytes = strings.values().find(|v| v.len() == 1)?[0];
    let name = std::str::from_utf8(bytes).ok()?;
    if name.trim().is_empty()
        || name.encode_utf16().count() > 64
        || name.chars().any(char::is_control)
    {
        return None;
    }
    Some(name.trim().to_owned())
}

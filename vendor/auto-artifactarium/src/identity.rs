//! Public game UID from a successful, RSA-verified Genshin login response.
//!
//! Reviewed 7.3 and 7.2 layouts, checked against retained official-server logins:
//! - 7.3: https://github.com/MeChen618/AstaPS/blob/d763a4a928fdac7c67cf18a4921845124cbeeaec/src/main/proto/GetPlayerTokenRsp.proto
//! - 7.2: https://github.com/MeChen618/AstaPS/blob/a49f51aa6f2787ffbc25cee46801b70dee860d23/src/main/proto/GetPlayerTokenRsp.proto
//! Account UID (field 6 in 7.3, field 5 in 7.2) and game UID (field 9) are
//! different identifiers. Never infer identity from PacketHead.user_id or
//! arbitrary large integers.
//!
//! Identity is accepted only for the reviewed layouts. Other client builds (for
//! example a channel build that changes the key ID or the seed field) are
//! reported through [`LoginLayout`] instead: it describes the shape of the
//! response so a capture can be diagnosed, and never carries the UID, an
//! account identifier, a token, a seed or key material.
use base64::{Engine, prelude::BASE64_STANDARD};
use protobuf::{Message, UnknownValueRef};
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey};

use crate::r#gen::protos::Unk;

#[derive(Clone, Copy)]
struct TokenSchema {
    uid_field: u32,
    retcode_field: u32,
    key_id_field: u32,
    server_rand_key_field: u32,
}

const REVIEWED_SCHEMAS: &[TokenSchema] = &[
    // Genshin 7.3 (AstaPS d763a4a928fdac7c67cf18a4921845124cbeeaec)
    TokenSchema {
        uid_field: 9,
        retcode_field: 11,
        key_id_field: 551,
        server_rand_key_field: 253,
    },
    // Genshin 7.2 (AstaPS a49f51aa6f2787ffbc25cee46801b70dee860d23)
    TokenSchema {
        uid_field: 9,
        retcode_field: 14,
        key_id_field: 440,
        server_rand_key_field: 477,
    },
];

/// Smallest plausible public game UID (9 digits). Internal server accounts use
/// shorter identifiers and are never an export identity.
const MIN_GAME_UID: u32 = 100_000_000;

/// Sanitized shape of one incoming login response.
///
/// Contains field numbers and scalar protocol values only. It is safe to log,
/// show in diagnostics and copy out of a capture session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginLayout {
    pub retcode: Option<u32>,
    pub key_id: Option<u32>,
    /// A game UID scalar was present in the reviewed field.
    pub has_game_uid: bool,
    /// Length-delimited fields whose value decrypts with a bundled RSA key to
    /// the eight-byte session seed. An unrecognized client build normally
    /// keeps the seed in a different field than the reviewed layout.
    pub seed_fields: Vec<u32>,
    /// One reviewed layout was accepted and produced a game UID.
    pub accepted: bool,
}

impl LoginLayout {
    /// Language-neutral single line for diagnostics. No identity data.
    pub fn summary(&self) -> String {
        let seeds = if self.seed_fields.is_empty() {
            "none".to_owned()
        } else {
            self.seed_fields
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        format!(
            "retcode={};keyId={};gameUid={};seedFields={};accepted={}",
            self.retcode
                .map_or_else(|| "none".to_owned(), |v| v.to_string()),
            self.key_id
                .map_or_else(|| "none".to_owned(), |v| v.to_string()),
            if self.has_game_uid {
                "present"
            } else {
                "absent"
            },
            seeds,
            self.accepted,
        )
    }
}

/// Scalar and seed fields read for one reviewed schema, before acceptance rules.
#[derive(Debug, Default)]
struct SchemaFields {
    game_uid: Option<u64>,
    retcode: Option<u32>,
    key_id: Option<u32>,
    server_rand_key: Option<Vec<u8>>,
}

fn read_schema_fields(message: &Unk, schema: TokenSchema) -> Option<SchemaFields> {
    let mut fields = SchemaFields::default();
    for (field, value) in message.unknown_fields().iter() {
        if field == schema.uid_field {
            match value {
                UnknownValueRef::Varint(value) if fields.game_uid.is_none() => {
                    fields.game_uid = Some(value);
                },
                _ => return None,
            }
        } else if field == schema.retcode_field {
            match value {
                UnknownValueRef::Varint(value)
                    if fields.retcode.is_none() && u32::try_from(value).is_ok() =>
                {
                    fields.retcode = Some(u32::try_from(value).ok()?);
                },
                _ => return None,
            }
        } else if field == schema.key_id_field {
            match value {
                UnknownValueRef::Varint(value)
                    if fields.key_id.is_none() && u32::try_from(value).is_ok() =>
                {
                    fields.key_id = Some(u32::try_from(value).ok()?);
                },
                _ => return None,
            }
        } else if field == schema.server_rand_key_field {
            match value {
                UnknownValueRef::LengthDelimited(value) if fields.server_rand_key.is_none() => {
                    fields.server_rand_key = Some(value.to_vec());
                },
                _ => return None,
            }
        }
    }
    Some(fields)
}

/// Acceptance rules for one reviewed schema.
fn accepted_uid(fields: &SchemaFields, rsa_keys: &[RsaPrivateKey]) -> Option<u32> {
    if fields.retcode.unwrap_or(0) != 0 || !matches!(fields.key_id, Some(4 | 5)) {
        return None;
    }
    let uid = u32::try_from(fields.game_uid?)
        .ok()
        .filter(|uid| *uid >= MIN_GAME_UID)?;
    // Verify this specific schema field, not a different RSA-shaped value in
    // the message. No authentication token, key or seed leaves this module.
    decrypts_to_seed(fields.server_rand_key.as_deref()?, rsa_keys).then_some(uid)
}

/// True when `value` is base64 text holding an eight-byte seed encrypted with a
/// bundled RSA private key's public counterpart.
fn decrypts_to_seed(value: &[u8], rsa_keys: &[RsaPrivateKey]) -> bool {
    let Ok(encrypted) = BASE64_STANDARD.decode(value) else {
        return false;
    };
    rsa_keys.iter().any(|key| {
        key.decrypt(Pkcs1v15Encrypt, &encrypted)
            .is_ok_and(|seed| seed.len() == 8)
    })
}

/// Field numbers of length-delimited values that decrypt with a bundled RSA
/// key to an eight-byte session seed. Only field numbers are retained.
fn decryptable_seed_fields(message: &Unk, rsa_keys: &[RsaPrivateKey]) -> Vec<u32> {
    let mut fields: Vec<u32> = message
        .unknown_fields()
        .iter()
        .filter_map(|(field, value)| match value {
            UnknownValueRef::LengthDelimited(value) if decrypts_to_seed(value, rsa_keys) => {
                Some(field)
            },
            _ => None,
        })
        .collect();
    fields.sort_unstable();
    fields.dedup();
    fields
}

/// Inspect one incoming login response once for both identity and diagnostics.
///
/// Returns the accepted game UID (only for an unambiguous reviewed layout) and
/// the sanitized layout summary. Returns `(None, None)` when the body is not a
/// protobuf message.
pub(crate) fn inspect(
    data: &[u8],
    rsa_keys: &[RsaPrivateKey],
) -> (Option<u32>, Option<LoginLayout>) {
    let Ok(message) = Unk::parse_from_bytes(data) else {
        return (None, None);
    };
    let seed_fields = decryptable_seed_fields(&message, rsa_keys);
    let mut accepted: Vec<u32> = Vec::new();
    let mut best: Option<(u8, SchemaFields)> = None;
    for &schema in REVIEWED_SCHEMAS {
        let Some(fields) = read_schema_fields(&message, schema) else {
            continue;
        };
        let uid = accepted_uid(&fields, rsa_keys);
        if let Some(uid) = uid {
            accepted.push(uid);
        }
        let seed_present = fields
            .server_rand_key
            .as_deref()
            .is_some_and(|value| decrypts_to_seed(value, rsa_keys));
        let score = (u8::from(uid.is_some()) << 4)
            | (u8::from(fields.retcode.is_some()) << 3)
            | (u8::from(fields.key_id.is_some()) << 2)
            | (u8::from(seed_present) << 1)
            | u8::from(fields.game_uid.is_some());
        if best
            .as_ref()
            .is_none_or(|(best_score, _)| score > *best_score)
        {
            best = Some((score, fields));
        }
    }
    // Reject ambiguous payloads that somehow satisfy multiple reviewed schemas.
    let uid = (accepted.len() == 1).then(|| accepted[0]);
    let layout = match best {
        Some((_, fields)) => LoginLayout {
            retcode: fields.retcode,
            key_id: fields.key_id,
            has_game_uid: fields.game_uid.is_some(),
            seed_fields,
            accepted: uid.is_some(),
        },
        None => LoginLayout {
            seed_fields,
            ..LoginLayout::default()
        },
    };
    (uid, Some(layout))
}

#[cfg(test)]
fn token_uid(data: &[u8], rsa_keys: &[RsaPrivateKey]) -> Option<u32> {
    inspect(data, rsa_keys).0
}

#[cfg(test)]
fn probe(data: &[u8], rsa_keys: &[RsaPrivateKey]) -> Option<LoginLayout> {
    inspect(data, rsa_keys).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use protobuf::CodedOutputStream;
    use rsa::{RsaPublicKey, pkcs1::DecodeRsaPrivateKey, rand_core::OsRng};

    fn key_4() -> RsaPrivateKey {
        RsaPrivateKey::from_pkcs1_pem(include_str!("../keys/private_key_4.pem")).unwrap()
    }

    fn key_5() -> RsaPrivateKey {
        RsaPrivateKey::from_pkcs1_pem(include_str!("../keys/private_key_5.pem")).unwrap()
    }

    fn token_for_schema(
        schema: TokenSchema,
        key: &RsaPrivateKey,
        key_id: u32,
        account_uid_field: u32,
        uid: u64,
        retcode: u32,
        seed_field: u32,
    ) -> Vec<u8> {
        let encrypted = RsaPublicKey::from(key)
            .encrypt(&mut OsRng, Pkcs1v15Encrypt, &123456789u64.to_be_bytes())
            .unwrap();
        let mut body = Vec::new();
        let mut out = CodedOutputStream::vec(&mut body);
        out.write_string(account_uid_field, "900000002").unwrap(); // HoYoverse account ID, not game UID.
        out.write_uint64(schema.uid_field, uid).unwrap();
        out.write_uint32(schema.retcode_field, retcode).unwrap();
        out.write_uint32(schema.key_id_field, key_id).unwrap();
        out.write_bytes(seed_field, BASE64_STANDARD.encode(encrypted).as_bytes())
            .unwrap();
        out.flush().unwrap();
        drop(out);
        body
    }

    fn token_7_2(uid: u64, retcode: u32, seed_field: u32) -> Vec<u8> {
        token_for_schema(
            REVIEWED_SCHEMAS[1],
            &key_4(),
            4,
            5,
            uid,
            retcode,
            seed_field,
        )
    }

    fn token_7_3(uid: u64, retcode: u32, seed_field: u32) -> Vec<u8> {
        token_for_schema(
            REVIEWED_SCHEMAS[0],
            &key_5(),
            5,
            6,
            uid,
            retcode,
            seed_field,
        )
    }

    /// A channel build: the seed still decrypts with a bundled key, but it is
    /// not in the reviewed field and the key ID is not one this decoder accepts.
    fn channel_token(uid: u64, retcode: u32, key_id: u32, seed_field: u32) -> Vec<u8> {
        token_for_schema(
            REVIEWED_SCHEMAS[1],
            &key_4(),
            key_id,
            5,
            uid,
            retcode,
            seed_field,
        )
    }

    #[test]
    fn successful_reviewed_tokens_export_only_their_game_uid() {
        let keys = [key_4(), key_5()];
        for uid in [100_000_000, 700_000_001, 800_000_001, u32::MAX] {
            assert_eq!(
                token_uid(&token_7_3(u64::from(uid), 0, 253), &keys),
                Some(uid)
            );
            assert_eq!(
                token_uid(&token_7_2(u64::from(uid), 0, 477), &keys),
                Some(uid)
            );
        }
    }

    #[test]
    fn identity_requires_success_and_a_reviewed_rsa_field() {
        let keys = [key_4(), key_5()];
        for body in [
            token_7_3(800_000_001, 1, 253),
            token_7_3(0, 0, 253),
            token_7_3(99_999_999, 0, 253),
            token_7_3(u64::from(u32::MAX) + 1, 0, 253),
            token_7_3(800_000_001, 0, 942),
            token_7_2(800_000_001, 1, 477),
            token_7_2(0, 0, 477),
            token_7_2(99_999_999, 0, 477),
            token_7_2(u64::from(u32::MAX) + 1, 0, 477),
            token_7_2(800_000_001, 0, 883),
            vec![0xff],
        ] {
            assert_eq!(token_uid(&body, &keys), None);
        }
        assert_eq!(token_uid(&token_7_3(800_000_001, 0, 253), &[]), None);
        assert_eq!(token_uid(&token_7_2(800_000_001, 0, 477), &[]), None);
    }

    #[test]
    fn conflicting_or_mistyped_identity_is_not_silently_accepted() {
        let keys = [key_4(), key_5()];
        for (schema, base_token) in [
            (REVIEWED_SCHEMAS[0], token_7_3(800_000_001, 0, 253)),
            (REVIEWED_SCHEMAS[1], token_7_2(800_000_001, 0, 477)),
        ] {
            for (field, wrong_type) in [
                (schema.uid_field, false),
                (schema.retcode_field, false),
                (schema.key_id_field, false),
                (schema.server_rand_key_field, true),
            ] {
                let mut body = base_token.clone();
                let mut out = CodedOutputStream::vec(&mut body);
                if wrong_type {
                    out.write_uint32(field, 1).unwrap();
                } else {
                    out.write_uint32(field, 800_000_002).unwrap();
                }
                out.flush().unwrap();
                drop(out);
                assert_eq!(token_uid(&body, &keys), None);
            }
        }
    }

    #[test]
    fn payload_matching_multiple_schemas_is_rejected() {
        let keys = [key_4(), key_5()];
        let mut combined = token_7_3(800_000_001, 0, 253);
        let encrypted = RsaPublicKey::from(&key_4())
            .encrypt(&mut OsRng, Pkcs1v15Encrypt, &123456789u64.to_be_bytes())
            .unwrap();
        let mut out = CodedOutputStream::vec(&mut combined);
        out.write_uint32(440, 4).unwrap();
        out.write_bytes(477, BASE64_STANDARD.encode(encrypted).as_bytes())
            .unwrap();
        out.flush().unwrap();
        drop(out);
        assert_eq!(token_uid(&combined, &keys), None);
    }

    #[test]
    fn reviewed_layouts_report_acceptance_without_identity_data() {
        let keys = [key_4(), key_5()];
        for (body, expected, forbidden_identity) in [
            (
                token_7_2(800_000_001, 0, 477),
                "retcode=0;keyId=4;gameUid=present;seedFields=477;accepted=true",
                "800000001",
            ),
            (
                token_7_3(800_000_001, 0, 253),
                "retcode=0;keyId=5;gameUid=present;seedFields=253;accepted=true",
                "900000002",
            ),
        ] {
            let layout = probe(&body, &keys).unwrap();
            assert!(layout.accepted);
            let summary = layout.summary();
            assert!(!summary.contains(forbidden_identity), "{summary}");
            assert_eq!(summary, expected);
        }
    }

    #[test]
    fn rejected_logins_keep_their_reviewed_schema_for_diagnostics() {
        let keys = [key_4(), key_5()];
        for (body, expected_retcode, expected_key_id, expected_seed) in [
            (token_7_2(800_000_001, 2007, 477), 2007, 4, 477),
            (token_7_3(800_000_001, 2007, 253), 2007, 5, 253),
        ] {
            assert_eq!(token_uid(&body, &keys), None);
            let layout = probe(&body, &keys).unwrap();
            assert!(!layout.accepted);
            assert_eq!(layout.retcode, Some(expected_retcode));
            assert_eq!(layout.key_id, Some(expected_key_id));
            assert_eq!(layout.seed_fields, vec![expected_seed]);
        }
    }

    #[test]
    fn channel_layout_is_reported_but_never_accepted() {
        let keys = [key_4(), key_5()];
        let body = channel_token(800_000_001, 0, 9, 477);
        assert_eq!(token_uid(&body, &keys), None);
        let layout = probe(&body, &keys).unwrap();
        assert!(!layout.accepted);
        assert_eq!(
            layout.summary(),
            "retcode=0;keyId=9;gameUid=present;seedFields=477;accepted=false"
        );

        // A moved seed field is visible even when the key ID matches.
        let moved = channel_token(800_000_001, 0, 4, 479);
        assert_eq!(token_uid(&moved, &keys), None);
        let layout = probe(&moved, &keys).unwrap();
        assert!(!layout.accepted);
        assert_eq!(layout.seed_fields, vec![479]);
        assert_eq!(
            layout.summary(),
            "retcode=0;keyId=4;gameUid=present;seedFields=479;accepted=false"
        );
    }

    #[test]
    fn probe_separates_non_token_payloads_from_unreviewed_layouts() {
        let keys = [key_4(), key_5()];
        assert_eq!(probe(&[0xff], &keys), None);
        // No seed at all: still a reportable layout, just not a login response.
        let layout = probe(&[8, 42], &keys).unwrap();
        assert_eq!(
            layout.summary(),
            "retcode=none;keyId=none;gameUid=absent;seedFields=none;accepted=false"
        );
    }
}

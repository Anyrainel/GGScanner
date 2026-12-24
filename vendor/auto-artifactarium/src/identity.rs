//! Public game UID from a successful, RSA-verified Genshin login response.
//!
//! Reviewed 7.3 and 7.2 layouts, checked against retained official-server logins:
//! - 7.3: https://github.com/MeChen618/AstaPS/blob/d763a4a928fdac7c67cf18a4921845124cbeeaec/src/main/proto/GetPlayerTokenRsp.proto
//! - 7.2: https://github.com/MeChen618/AstaPS/blob/a49f51aa6f2787ffbc25cee46801b70dee860d23/src/main/proto/GetPlayerTokenRsp.proto
//! Account UID (field 6 in 7.3, field 5 in 7.2) and game UID (field 9) are
//! different identifiers. Never infer identity from PacketHead.user_id or
//! arbitrary large integers.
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

fn token_uid_with_schema(
    message: &Unk,
    rsa_keys: &[RsaPrivateKey],
    schema: TokenSchema,
) -> Option<u32> {
    let mut uid = None;
    let mut retcode = None;
    let mut key_id = None;
    let mut server_rand_key = None;
    for (field, value) in message.unknown_fields().iter() {
        if field == schema.uid_field {
            match value {
                UnknownValueRef::Varint(value) if uid.is_none() => uid = Some(value),
                _ => return None,
            }
        } else if field == schema.retcode_field {
            match value {
                UnknownValueRef::Varint(value) if retcode.is_none() => retcode = Some(value),
                _ => return None,
            }
        } else if field == schema.key_id_field {
            match value {
                UnknownValueRef::Varint(value) if key_id.is_none() => key_id = Some(value),
                _ => return None,
            }
        } else if field == schema.server_rand_key_field {
            match value {
                UnknownValueRef::LengthDelimited(value) if server_rand_key.is_none() => {
                    server_rand_key = Some(value);
                },
                _ => return None,
            }
        }
    }
    if retcode.unwrap_or(0) != 0 || !matches!(key_id, Some(4 | 5)) {
        return None;
    }
    let uid = u32::try_from(uid?).ok().filter(|uid| *uid >= 100_000_000)?;
    let encrypted = BASE64_STANDARD.decode(server_rand_key?).ok()?;
    // Verify this specific schema field, not a different RSA-shaped value in
    // the message. No authentication token, key or seed leaves this module.
    rsa_keys
        .iter()
        .any(|key| {
            key.decrypt(Pkcs1v15Encrypt, &encrypted)
                .is_ok_and(|seed| seed.len() == 8)
        })
        .then_some(uid)
}

pub(crate) fn token_uid(data: &[u8], rsa_keys: &[RsaPrivateKey]) -> Option<u32> {
    let message = Unk::parse_from_bytes(data).ok()?;
    let mut matched = REVIEWED_SCHEMAS
        .iter()
        .filter_map(|&schema| token_uid_with_schema(&message, rsa_keys, schema));
    let uid = matched.next()?;
    // Reject ambiguous payloads that somehow satisfy multiple reviewed schemas.
    matched.next().is_none().then_some(uid)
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
}

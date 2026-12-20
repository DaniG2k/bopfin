use sable_core_ext::crypto::{
    CryptoError, JellyfinPasswordHash, constant_time_eq, crc32, hash_password_argon2id,
    hash_password_argon2id_with_params, hash_password_pbkdf2_sha512, pbkdf2_hmac_sha512,
    verify_jellyfin_pbkdf2_sha512, verify_password, verify_password_argon2id,
};

/// Ported from `Jellyfin.Model.Tests/Cryptography/PasswordHashTests.cs::Ctor_Empty_ThrowsArgumentException`.
#[test]
fn jellyfin_password_hash_rejects_empty_id() {
    let err = JellyfinPasswordHash::new("", Vec::new(), Vec::new(), Vec::new()).unwrap_err();
    assert_eq!(err, CryptoError::EmptyInput);
}

/// Ported from `Jellyfin.Model.Tests/Cryptography/PasswordHashTests.cs::Parse_Valid_Success`
/// and `ToString_Roundtrip_Success`.
#[test]
fn jellyfin_password_hash_parse_valid_and_roundtrip_ported() {
    let hash_hex = "62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D";
    let hash_bytes = hex::decode(hash_hex).unwrap();
    let salt_bytes = hex::decode("69F420").unwrap();

    // 1. Id only
    let p = JellyfinPasswordHash::parse("$PBKDF2").unwrap();
    assert_eq!(p.id(), "PBKDF2");
    assert!(p.parameters().is_empty());
    assert!(p.salt().is_empty());
    assert!(p.hash().is_empty());
    assert_eq!(p.to_string(), "$PBKDF2");

    // 2. Id + single parameter
    let p = JellyfinPasswordHash::parse("$PBKDF2$iterations=1000").unwrap();
    assert_eq!(p.parameter("iterations"), Some("1000"));
    assert_eq!(p.to_string(), "$PBKDF2$iterations=1000");

    // 3. Id + multiple parameters
    let p = JellyfinPasswordHash::parse("$PBKDF2$iterations=1000,m=120").unwrap();
    assert_eq!(p.parameter("iterations"), Some("1000"));
    assert_eq!(p.parameter("m"), Some("120"));
    assert_eq!(p.to_string(), "$PBKDF2$iterations=1000,m=120");

    // 4. Id + hash
    let s4 = format!("$PBKDF2${hash_hex}");
    let p = JellyfinPasswordHash::parse(&s4).unwrap();
    assert_eq!(p.hash(), hash_bytes.as_slice());
    assert!(p.salt().is_empty());
    assert_eq!(p.to_string(), s4);

    // 5. Id + salt + hash
    let s5 = format!("$PBKDF2$69F420${hash_hex}");
    let p = JellyfinPasswordHash::parse(&s5).unwrap();
    assert_eq!(p.salt(), salt_bytes.as_slice());
    assert_eq!(p.hash(), hash_bytes.as_slice());
    assert_eq!(p.to_string(), s5);

    // 6. Id + parameter + hash
    let s6 = format!("$PBKDF2$iterations=1000${hash_hex}");
    let p = JellyfinPasswordHash::parse(&s6).unwrap();
    assert_eq!(p.parameter("iterations"), Some("1000"));
    assert!(p.salt().is_empty());
    assert_eq!(p.hash(), hash_bytes.as_slice());
    assert_eq!(p.to_string(), s6);

    // 7. Id + parameters + hash
    let s7 = format!("$PBKDF2$iterations=1000,m=120${hash_hex}");
    let p = JellyfinPasswordHash::parse(&s7).unwrap();
    assert_eq!(p.parameter("m"), Some("120"));
    assert_eq!(p.hash(), hash_bytes.as_slice());
    assert_eq!(p.to_string(), s7);

    // 8. Id + parameters + salt + hash
    let s8 = format!("$PBKDF2$iterations=1000,m=120$69F420${hash_hex}");
    let p = JellyfinPasswordHash::parse(&s8).unwrap();
    assert_eq!(p.parameter("iterations"), Some("1000"));
    assert_eq!(p.parameter("m"), Some("120"));
    assert_eq!(p.salt(), salt_bytes.as_slice());
    assert_eq!(p.hash(), hash_bytes.as_slice());
    assert_eq!(p.to_string(), s8);
}

/// Ported from `Jellyfin.Model.Tests/Cryptography/PasswordHashTests.cs::Parse_InvalidFormat_ThrowsFormatException`.
#[test]
fn jellyfin_password_hash_parse_invalid_formats_ported() {
    let invalid = [
        "",
        "$",
        "$$",
        "PBKDF2$",
        "$PBKDF2$$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$iterations=1000$$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$iterations=1000$69F420$",
        "$PBKDF2$=$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$=1000$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$iterations=$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$iterations=1000$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D$",
        "$PBKDF2$iterations=1000$69F420$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D$",
        "$PBKDF2$iterations=1000$69F420$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D$anotherone",
        "$PBKDF2$iterations=1000$invalidstalt$62FBA410AFCA5B4475F35137AB2E8596B127E4D927BA23F6CC05C067E897042D",
        "$PBKDF2$iterations=1000$69F420$invalid hash",
        "$PBKDF2$69F420$",
    ];

    for bad in invalid {
        assert!(
            JellyfinPasswordHash::parse(bad).is_err(),
            "expected parse error for '{bad}'"
        );
    }
}

#[test]
fn pbkdf2_hmac_sha512_matches_reference_vectors_and_jellyfin_format() {
    let mut out = [0u8; 64];

    pbkdf2_hmac_sha512(b"password", b"salt", 1, &mut out).unwrap();
    assert_eq!(
        hex::encode_upper(out),
        "867F70CF1ADE02CFF3752599A3A53DC4AF34C7A669815AE5D513554E1C8CF252\
         C02D470A285A0501BAD999BFE943C08F050235D7D68B1DA55E63F73B60A57FCE"
    );

    pbkdf2_hmac_sha512(b"password", b"salt", 2, &mut out).unwrap();
    assert_eq!(
        hex::encode_upper(out),
        "E1D9C16AA681708A45F5C7C4E215CEB66E011A2E9F0040713F18AEFDB866D53C\
         F76CAB2868A39B9F7840EDCE4FEF5A82BE67335C77A6068E04112754F27CCF4E"
    );

    pbkdf2_hmac_sha512(b"password", b"salt", 4096, &mut out).unwrap();
    assert_eq!(
        hex::encode_upper(out),
        "D197B1B33DB0143E018B12F3D1D1479E6CDEBDCC97C5C0F87F6902E072F457B5\
         143F30602641B3D55CD335988CB36B84376060ECD532E039B742A239434AF2D5"
    );

    // Zero iterations must fail.
    assert!(pbkdf2_hmac_sha512(b"password", b"salt", 0, &mut out).is_err());

    // Roundtrip Jellyfin PBKDF2-SHA512 password record + unified verify_password
    let record =
        hash_password_pbkdf2_sha512("correct-horse-battery-staple", b"sable-salt", 1_000).unwrap();
    let encoded = record.to_string();
    assert!(encoded.starts_with("$PBKDF2-SHA512$iterations=1000$"));

    let reparsed = JellyfinPasswordHash::parse(&encoded).unwrap();
    assert!(verify_jellyfin_pbkdf2_sha512("correct-horse-battery-staple", &reparsed).unwrap());
    assert!(!verify_jellyfin_pbkdf2_sha512("wrong-password", &reparsed).unwrap());

    assert!(verify_password("correct-horse-battery-staple", &encoded).unwrap());
    assert!(!verify_password("wrong-password", &encoded).unwrap());

    // Omitting `iterations` defaults to 1000 iterations and respects shorter 32-byte digest length.
    let mut dk32 = [0u8; 32];
    pbkdf2_hmac_sha512(b"legacy-pass", b"salt1234", 1_000, &mut dk32).unwrap();
    let legacy_str = format!(
        "$PBKDF2-SHA512${}${}",
        hex::encode_upper(b"salt1234"),
        hex::encode_upper(dk32)
    );
    assert!(verify_password("legacy-pass", &legacy_str).unwrap());
    assert!(!verify_password("wrong-legacy", &legacy_str).unwrap());
}

#[test]
fn argon2id_hashing_verification_and_salt_uniqueness() {
    // Fast test params for rapid iteration, plus one full default-params check.
    let h1 = hash_password_argon2id_with_params("sable-secret", 4096, 2, 1).unwrap();
    let h2 = hash_password_argon2id_with_params("sable-secret", 4096, 2, 1).unwrap();

    assert!(h1.starts_with("$argon2id$v=19$"));
    assert_ne!(h1, h2, "each Argon2id hash must use a unique random salt");

    assert!(verify_password_argon2id("sable-secret", &h1).unwrap());
    assert!(!verify_password_argon2id("wrong-secret", &h1).unwrap());
    assert!(verify_password("sable-secret", &h1).unwrap());
    assert!(!verify_password("wrong-secret", &h1).unwrap());

    // Default OWASP params roundtrip
    let default_hash = hash_password_argon2id("default-param-pass").unwrap();
    assert!(default_hash.starts_with("$argon2id$v=19$"));
    assert!(verify_password_argon2id("default-param-pass", &default_hash).unwrap());
    assert!(!verify_password_argon2id("other-pass", &default_hash).unwrap());

    // Malformed / unsupported hashes return Err
    assert!(verify_password_argon2id("x", "").is_err());
    assert!(verify_password_argon2id("x", "not-a-phc-hash").is_err());
    assert!(verify_password("x", "$md5$deadbeef").is_err());
}

#[test]
fn constant_time_eq_checks_content_and_length() {
    assert!(constant_time_eq(b"", b""));
    assert!(constant_time_eq(b"abcdef", b"abcdef"));
    assert!(!constant_time_eq(b"abcdef", b"abcdeg"));
    assert!(!constant_time_eq(b"abcdef", b"abcde"));
}

/// Ported from `Jellyfin.Common.Tests/Crc32Tests.cs`.
#[test]
fn crc32_ported_jellyfin_vectors() {
    assert_eq!(crc32(&[]), 0);
    assert_eq!(
        crc32(b"The quick brown fox jumps over the lazy dog"),
        0x414f_a339
    );
    assert_eq!(
        crc32(
            &hex::decode("0000000000000000000000000000000000000000000000000000000000000000")
                .unwrap()
        ),
        0x190a_55ad
    );
    assert_eq!(
        crc32(
            &hex::decode("FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF")
                .unwrap()
        ),
        0xff6c_ab0b
    );
    assert_eq!(
        crc32(
            &hex::decode("000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")
                .unwrap()
        ),
        0x9126_7e8a
    );
}

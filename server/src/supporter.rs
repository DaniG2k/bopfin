//! Supporter Keys: a voluntary, one-time way to support Bopfin's development.
//!
//! A key unlocks nothing: every feature works without one. It is verified entirely offline,
//! against the Ed25519 public key built into Bopfin, so activating it never phones home.
//!
//! A key reads `BOPFIN-SUP-<payload>.<signature>`, both parts unpadded URL-safe base64. The
//! payload is a small JSON object; the signature covers the ASCII text `BOPFIN-SUP-<payload>`,
//! so that it cannot be mistaken for a signature of anything else.

use std::fmt;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// The key that signs every Supporter Key. Only its public half is ever part of Bopfin.
pub const DEFAULT_PUBKEY_HEX: &str = "66f4bb5c4ab6b93a8c74d24f3d87834e09515e2a8b5ec3b0d865cbca5626ce5c";

pub const PREFIX: &str = "BOPFIN-SUP-";
/// The largest decoded payload accepted.
pub const MAX_PAYLOAD_BYTES: usize = 512;
/// Longer than any key the payload limit allows, with room for the whitespace around it.
pub const MAX_KEY_CHARS: usize = 1024;
pub const MAX_NAME_CHARS: usize = 80;
const MAX_ISSUED_CHARS: usize = 32;
const VERSION: u32 = 1;

/// PKCS#8 wrapping of an Ed25519 private key, as written by `openssl genpkey -algorithm ED25519`:
/// the 32-byte seed follows these 16 bytes.
const PKCS8_ED25519_PREFIX: [u8; 16] =
    [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum SupporterTier {
    Individual,
    Server,
}

impl SupporterTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Individual => "Individual Supporter",
            Self::Server => "Server Supporter",
        }
    }
}

/// What a valid key says about its supporter, as the API shows it. The key itself and its
/// receipt id are never part of it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SupporterInfo {
    pub tier: SupporterTier,
    pub name: Option<String>,
    /// The day the key was issued, `YYYY-MM-DD`.
    pub issued_at: String,
}

/// The signed contents of a key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payload {
    pub v: u32,
    pub t: SupporterTier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n: Option<String>,
    pub i: String,
    /// The receipt this key was issued for: it only makes every key unique.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    Format,
    Signature,
    TooLarge,
    Payload,
    Version,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Format => "This is not a Bopfin Supporter Key: it should look like BOPFIN-SUP-…",
            Self::Signature => "This Supporter Key's signature is not valid",
            Self::TooLarge => "This Supporter Key is too long",
            Self::Payload => "This Supporter Key's contents are not valid",
            Self::Version => "This Supporter Key was made for a newer version of Bopfin",
        })
    }
}

impl std::error::Error for KeyError {}

/// A verified key, ready to be stored as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupporterKey {
    /// The key without the whitespace around it.
    pub key: String,
    pub info: SupporterInfo,
}

/// Checks a key's signature and contents, without going online.
pub fn verify(key: &str, pubkey: &VerifyingKey) -> Result<SupporterKey, KeyError> {
    let key = key.trim();
    if key.len() > MAX_KEY_CHARS {
        return Err(KeyError::TooLarge);
    }
    let (signed, signature) = key.rsplit_once('.').ok_or(KeyError::Format)?;
    let encoded = signed.strip_prefix(PREFIX).ok_or(KeyError::Format)?;
    if encoded.len() > encoded_len(MAX_PAYLOAD_BYTES) {
        return Err(KeyError::TooLarge);
    }
    let payload = URL_SAFE_NO_PAD.decode(encoded).map_err(|_| KeyError::Format)?;
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(KeyError::TooLarge);
    }
    let signature = URL_SAFE_NO_PAD.decode(signature).map_err(|_| KeyError::Format)?;
    let signature = Signature::from_slice(&signature).map_err(|_| KeyError::Format)?;
    pubkey.verify_strict(signed.as_bytes(), &signature).map_err(|_| KeyError::Signature)?;
    let payload: Payload = serde_json::from_slice(&payload).map_err(|_| KeyError::Payload)?;
    let info = payload.info()?;
    Ok(SupporterKey { key: key.to_owned(), info })
}

/// How many characters unpadded base64 needs for this many bytes.
const fn encoded_len(bytes: usize) -> usize {
    (bytes * 4).div_ceil(3)
}

impl Payload {
    pub fn new(tier: SupporterTier, name: Option<String>, issued: String, id: Option<String>) -> Self {
        Self { v: VERSION, t: tier, n: name, i: issued, id }
    }

    fn info(self) -> Result<SupporterInfo, KeyError> {
        if self.v != VERSION {
            return Err(KeyError::Version);
        }
        Ok(SupporterInfo {
            tier: self.t,
            name: self.n.as_deref().and_then(clean_name),
            issued_at: issued_day(&self.i)?,
        })
    }
}

/// Trimmed, without control characters and at most [`MAX_NAME_CHARS`] long; `None` if empty.
fn clean_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The `YYYY-MM-DD` that the issue date starts with; a time of day may follow.
fn issued_day(issued: &str) -> Result<String, KeyError> {
    let issued = issued.trim();
    if issued.len() > MAX_ISSUED_CHARS || !issued.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(KeyError::Payload);
    }
    let (day, rest) = issued.split_at_checked(10).ok_or(KeyError::Payload)?;
    let shape = day.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    let valid = shape
        && chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()
        && (rest.is_empty() || rest.starts_with('T'));
    if valid { Ok(day.to_owned()) } else { Err(KeyError::Payload) }
}

/// Signs a payload into a key.
pub fn sign(payload: &Payload, key: &SigningKey) -> String {
    let json = serde_json::to_vec(payload).expect("a payload is always valid JSON");
    let signed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(json));
    let signature = key.sign(signed.as_bytes());
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
}

/// A public key from its 64 hexadecimal digits.
pub fn parse_pubkey(hex: &str) -> Result<VerifyingKey, String> {
    let bytes = parse_hex32(hex).ok_or("the public key must be 64 hexadecimal digits")?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| "this is not a valid Ed25519 public key".to_owned())
}

/// The public key that is built into Bopfin.
pub fn default_pubkey() -> VerifyingKey {
    parse_pubkey(DEFAULT_PUBKEY_HEX).expect("the built-in public key is valid")
}

/// A private key from its 32-byte seed in hexadecimal, or a PKCS#8 file in PEM or DER form.
pub fn parse_signing_key(text: &str) -> Result<SigningKey, String> {
    if let Some(seed) = parse_hex32(text) {
        return Ok(SigningKey::from_bytes(&seed));
    }
    let der = if text.contains("-----BEGIN") {
        let body: String = text
            .lines()
            .map(str::trim)
            .skip_while(|line| *line != "-----BEGIN PRIVATE KEY-----")
            .skip(1)
            .take_while(|line| !line.starts_with("-----END"))
            .collect();
        base64::engine::general_purpose::STANDARD.decode(body).map_err(|_| "the PEM file is not valid base64")?
    } else {
        return Err("expected 64 hexadecimal digits or a PKCS#8 PEM file (BEGIN PRIVATE KEY)".into());
    };
    signing_key_from_der(&der)
}

/// The seed out of a PKCS#8 Ed25519 private key.
pub fn signing_key_from_der(der: &[u8]) -> Result<SigningKey, String> {
    let seed = der
        .strip_prefix(&PKCS8_ED25519_PREFIX[..])
        .and_then(|seed| <[u8; 32]>::try_from(seed).ok())
        .ok_or("this is not an Ed25519 private key in PKCS#8 form")?;
    Ok(SigningKey::from_bytes(&seed))
}

fn parse_hex32(text: &str) -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(text.trim(), &mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: [u8; 32] = [7; 32];

    fn signer() -> SigningKey {
        SigningKey::from_bytes(&SEED)
    }

    fn payload() -> Payload {
        Payload::new(SupporterTier::Individual, Some("Daniele".into()), "2026-12-21".into(), Some("cs_1".into()))
    }

    fn sign_json(json: &str) -> String {
        let signed = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(json));
        format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signer().sign(signed.as_bytes()).to_bytes()))
    }

    #[test]
    fn built_in_public_key_is_valid() {
        assert_eq!(hex::encode(default_pubkey().to_bytes()), DEFAULT_PUBKEY_HEX);
    }

    #[test]
    fn signed_keys_verify() {
        let key = sign(&payload(), &signer());
        assert!(key.starts_with(PREFIX));
        let verified = verify(&format!("  {key}\n"), &signer().verifying_key()).unwrap();
        assert_eq!(verified.key, key);
        let info = SupporterInfo {
            tier: SupporterTier::Individual,
            name: Some("Daniele".into()),
            issued_at: "2026-12-21".into(),
        };
        assert_eq!(verified.info, info);
        let json = serde_json::to_value(&verified.info).unwrap();
        assert_eq!(json, serde_json::json!({ "tier": "individual", "name": "Daniele", "issued_at": "2026-12-21" }));
    }

    #[test]
    fn server_keys_without_name_verify() {
        let key = sign(&Payload::new(SupporterTier::Server, None, "2026-01-02".into(), None), &signer());
        let info = verify(&key, &signer().verifying_key()).unwrap().info;
        assert_eq!((info.tier, info.name, info.issued_at.as_str()), (SupporterTier::Server, None, "2026-01-02"));
    }

    #[test]
    fn rejects_other_keys_and_tampering() {
        let pubkey = signer().verifying_key();
        let key = sign(&payload(), &signer());
        assert_eq!(verify(&key, &default_pubkey()), Err(KeyError::Signature));

        let (signed, signature) = key.rsplit_once('.').unwrap();
        let other = sign(&Payload { t: SupporterTier::Server, ..payload() }, &signer());
        let other_signed = other.rsplit_once('.').unwrap().0;
        assert_eq!(verify(&format!("{other_signed}.{signature}"), &pubkey), Err(KeyError::Signature));

        let mut bytes = URL_SAFE_NO_PAD.decode(signature).unwrap();
        bytes[10] ^= 1;
        let tampered = format!("{signed}.{}", URL_SAFE_NO_PAD.encode(&bytes));
        assert_eq!(verify(&tampered, &pubkey), Err(KeyError::Signature));

        for bad in [
            "",
            "BOPFIN-SUP-",
            &key.replacen(PREFIX, "BOPFIN-SUQ-", 1),
            &key.replacen(PREFIX, "bopfin-sup-", 1),
            &key[PREFIX.len()..],
            signed,
            &format!("{signed}.{}", &signature[..40]),
            &format!("{signed}.{signature}="),
            &format!("{signed}.!{}", &signature[1..]),
        ] {
            assert_eq!(verify(bad, &pubkey), Err(KeyError::Format), "{bad}");
        }
    }

    #[test]
    fn rejects_unsupported_contents() {
        let pubkey = signer().verifying_key();
        let version = r#"{"v":2,"t":"individual","i":"2026-12-21"}"#;
        assert_eq!(verify(&sign_json(version), &pubkey), Err(KeyError::Version));
        for bad in [
            "not json",
            r#"{"v":1,"t":"lifetime","i":"2026-12-21"}"#,
            r#"{"v":1,"t":"server"}"#,
            r#"{"v":1,"t":"server","i":""}"#,
            r#"{"v":1,"t":"server","i":"2026-13-01"}"#,
            r#"{"v":1,"t":"server","i":"21/12/2026"}"#,
            r#"{"v":1,"t":"server","i":"2026-1-021"}"#,
            r#"{"v":1,"t":"server","i":"2026-12-21 extra"}"#,
            r#"{"v":1,"t":"server","i":"2026-12-21T00:00:00.000000000000000Z"}"#,
        ] {
            assert_eq!(verify(&sign_json(bad), &pubkey), Err(KeyError::Payload), "{bad}");
        }
        let timestamp = r#"{"v":1,"t":"server","i":"2026-12-21T10:00:00Z"}"#;
        assert_eq!(verify(&sign_json(timestamp), &pubkey).unwrap().info.issued_at, "2026-12-21");
    }

    #[test]
    fn rejects_oversized_payloads() {
        let pubkey = signer().verifying_key();
        let name = "x".repeat(MAX_PAYLOAD_BYTES);
        let key = sign(&Payload { n: Some(name), ..payload() }, &signer());
        assert_eq!(verify(&key, &pubkey), Err(KeyError::TooLarge));
        let json = |id: usize| format!(r#"{{"v":1,"t":"server","i":"2026-12-21","id":"{}"}}"#, "x".repeat(id));
        let fits = MAX_PAYLOAD_BYTES - json(0).len();
        assert!(verify(&sign_json(&json(fits)), &pubkey).is_ok());
        let json = json(fits + 1);
        assert_eq!(verify(&sign_json(&json), &pubkey), Err(KeyError::TooLarge));
        assert_eq!(verify(&format!("{PREFIX}{}", "A".repeat(2000)), &pubkey), Err(KeyError::TooLarge));
    }

    #[test]
    fn names_are_cleaned_up() {
        let pubkey = signer().verifying_key();
        let named = |name: &str| {
            let key = sign(&Payload { n: Some(name.into()), ..payload() }, &signer());
            verify(&key, &pubkey).unwrap().info.name
        };
        assert_eq!(named("  Ada \n"), Some("Ada".into()));
        assert_eq!(named("   "), None);
        assert_eq!(named("A\u{0}d\u{1b}a"), Some("Ada".into()));
        assert_eq!(named(&"é".repeat(100)).unwrap().chars().count(), MAX_NAME_CHARS);
    }

    #[test]
    fn reads_private_keys() {
        let pubkey = signer().verifying_key();
        assert_eq!(parse_signing_key(&hex::encode(SEED)).unwrap().verifying_key(), pubkey);
        let der = [&PKCS8_ED25519_PREFIX[..], &SEED].concat();
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
            base64::engine::general_purpose::STANDARD.encode(&der)
        );
        assert_eq!(parse_signing_key(&pem).unwrap().verifying_key(), pubkey);
        assert!(parse_signing_key("-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----").is_err());
        assert!(parse_signing_key("abc").is_err());
        assert!(signing_key_from_der(&der[..47]).is_err());
    }

    #[test]
    fn parses_public_keys() {
        assert!(parse_pubkey(DEFAULT_PUBKEY_HEX).is_ok());
        assert!(parse_pubkey(&DEFAULT_PUBKEY_HEX[..62]).is_err());
        assert!(parse_pubkey(&"g".repeat(64)).is_err());
    }
}

//! Password cryptography (Argon2id + Jellyfin PBKDF2-SHA512 format parsing & verification),
//! constant-time equality comparison, and IEEE 802.3 CRC-32 checksums.

use std::fmt;

use argon2::password_hash::phc::PasswordHash as PhcPasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha512;
use subtle::ConstantTimeEq;

/// Default PBKDF2 iteration count used by Jellyfin when an `iterations` parameter is omitted.
pub const DEFAULT_PBKDF2_ITERATIONS: u32 = 1_000;

/// Modern PBKDF2-HMAC-SHA512 iteration count used by Jellyfin 10.9+.
pub const JELLYFIN_PBKDF2_ITERATIONS: u32 = 210_000;

/// Errors returned by password hashing, parsing, or verification operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoError {
    /// Input string was empty.
    EmptyInput,
    /// Password hash string does not conform to expected format.
    InvalidFormat(String),
    /// Invalid hexadecimal encoding in salt or hash.
    InvalidHex(String),
    /// Invalid KDF parameter (e.g. zero iterations or invalid Argon2 parameters).
    InvalidParameter(String),
    /// Unsupported hash algorithm identifier.
    UnsupportedAlgorithm(String),
    /// Underlying Argon2 error.
    Argon2(String),
}

impl fmt::Display for CryptoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "password hash input is empty"),
            Self::InvalidFormat(msg) => write!(f, "invalid password hash format: {msg}"),
            Self::InvalidHex(msg) => write!(f, "invalid hex encoding in password hash: {msg}"),
            Self::InvalidParameter(msg) => write!(f, "invalid KDF parameter: {msg}"),
            Self::UnsupportedAlgorithm(alg) => write!(f, "unsupported hash algorithm: {alg}"),
            Self::Argon2(msg) => write!(f, "Argon2 error: {msg}"),
        }
    }
}

impl std::error::Error for CryptoError {}

/// Compares two byte slices in constant time (with respect to their contents).
///
/// Returns `false` immediately if lengths differ, and evaluates every byte without
/// short-circuiting when lengths are equal.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    bool::from(a.ct_eq(b))
}

/// Hashes `password` using Argon2id v19 with default OWASP-recommended parameters and a
/// fresh cryptographically random salt, returning a PHC string (`$argon2id$v=19$...`).
pub fn hash_password_argon2id(password: &str) -> Result<String, CryptoError> {
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::default());
    argon2
        .hash_password(password.as_bytes())
        .map(|phc| phc.to_string())
        .map_err(|e| CryptoError::Argon2(e.to_string()))
}

/// Hashes `password` using Argon2id v19 with caller-specified `Params` (memory KiB,
/// iterations, parallelism) and a fresh random salt.
pub fn hash_password_argon2id_with_params(
    password: &str,
    m_cost: u32,
    t_cost: u32,
    p_cost: u32,
) -> Result<String, CryptoError> {
    let params = Params::new(m_cost, t_cost, p_cost, None)
        .map_err(|e| CryptoError::InvalidParameter(e.to_string()))?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password(password.as_bytes())
        .map(|phc| phc.to_string())
        .map_err(|e| CryptoError::Argon2(e.to_string()))
}

/// Verifies `password` against an Argon2id PHC hash string (`$argon2id$...`).
///
/// Returns `Ok(true)` if the password matches, `Ok(false)` if it does not match, and
/// `Err` if the stored PHC string is malformed or not an Argon2id hash.
pub fn verify_password_argon2id(password: &str, phc_hash: &str) -> Result<bool, CryptoError> {
    if phc_hash.is_empty() {
        return Err(CryptoError::EmptyInput);
    }
    let parsed =
        PhcPasswordHash::new(phc_hash).map_err(|e| CryptoError::InvalidFormat(e.to_string()))?;
    if parsed.algorithm.as_str() != "argon2id" {
        return Err(CryptoError::UnsupportedAlgorithm(
            parsed.algorithm.as_str().to_owned(),
        ));
    }

    match Argon2::default().verify_password(password.as_bytes(), &parsed) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::PasswordInvalid) => Ok(false),
        Err(e) => Err(CryptoError::Argon2(e.to_string())),
    }
}

/// Parsed representation of Jellyfin's `$ID[$k=v,...][$SALT_HEX][$HASH_HEX]` password hash format.
///
/// Mirrors `MediaBrowser.Model.Cryptography.PasswordHash`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JellyfinPasswordHash {
    id: String,
    parameters: Vec<(String, String)>,
    salt: Vec<u8>,
    hash: Vec<u8>,
}

impl JellyfinPasswordHash {
    /// Constructs a new `JellyfinPasswordHash`, rejecting an empty algorithm `id`.
    pub fn new(
        id: impl Into<String>,
        hash: Vec<u8>,
        salt: Vec<u8>,
        parameters: Vec<(String, String)>,
    ) -> Result<Self, CryptoError> {
        let id = id.into();
        if id.is_empty() {
            return Err(CryptoError::EmptyInput);
        }
        Ok(Self {
            id,
            parameters,
            salt,
            hash,
        })
    }

    /// Algorithm identifier (e.g. `"PBKDF2-SHA512"`, `"PBKDF2"`).
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Ordered key-value parameters.
    #[must_use]
    pub fn parameters(&self) -> &[(String, String)] {
        &self.parameters
    }

    /// Looks up a parameter value by key.
    #[must_use]
    pub fn parameter(&self, key: &str) -> Option<&str> {
        self.parameters
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Salt bytes (may be empty).
    #[must_use]
    pub fn salt(&self) -> &[u8] {
        &self.salt
    }

    /// Derived hash bytes (may be empty).
    #[must_use]
    pub fn hash(&self) -> &[u8] {
        &self.hash
    }

    /// Parses a Jellyfin password hash string.
    ///
    /// Supported layouts (matching `Jellyfin.Model.Tests/Cryptography/PasswordHashTests.cs`):
    /// - `$ID`
    /// - `$ID$k=v[,k2=v2...]`
    /// - `$ID$HASH_HEX`
    /// - `$ID$SALT_HEX$HASH_HEX`
    /// - `$ID$k=v[,...]$HASH_HEX`
    /// - `$ID$k=v[,...]$SALT_HEX$HASH_HEX`
    pub fn parse(input: &str) -> Result<Self, CryptoError> {
        if input.is_empty() {
            return Err(CryptoError::EmptyInput);
        }
        let Some(rest) = input.strip_prefix('$') else {
            return Err(CryptoError::InvalidFormat(
                "hash must start with '$'".to_owned(),
            ));
        };

        let segments: Vec<&str> = rest.split('$').collect();
        if segments.is_empty() || segments.len() > 4 {
            return Err(CryptoError::InvalidFormat(format!(
                "expected 1..=4 segments, got {}",
                segments.len()
            )));
        }
        if segments.iter().any(|s| s.is_empty()) {
            return Err(CryptoError::InvalidFormat(
                "empty segment in password hash".to_owned(),
            ));
        }

        let id = segments[0].to_owned();
        let mut cursor = &segments[1..];
        let mut parameters = Vec::new();

        if let Some(&first) = cursor.first()
            && first.contains('=')
        {
            for pair in first.split(',') {
                let Some((k, v)) = pair.split_once('=') else {
                    return Err(CryptoError::InvalidFormat(format!(
                        "malformed parameter '{pair}'"
                    )));
                };
                if k.is_empty() || v.is_empty() || v.contains('=') {
                    return Err(CryptoError::InvalidFormat(format!(
                        "malformed parameter '{pair}'"
                    )));
                }
                parameters.push((k.to_owned(), v.to_owned()));
            }
            cursor = &cursor[1..];
        }

        let (salt, hash) = match cursor {
            [] => (Vec::new(), Vec::new()),
            [hash_hex] => {
                let hash = decode_hex(hash_hex)?;
                (Vec::new(), hash)
            }
            [salt_hex, hash_hex] => {
                let salt = decode_hex(salt_hex)?;
                let hash = decode_hex(hash_hex)?;
                (salt, hash)
            }
            _ => {
                return Err(CryptoError::InvalidFormat(
                    "unexpected extra segments after parameters".to_owned(),
                ));
            }
        };

        Ok(Self {
            id,
            parameters,
            salt,
            hash,
        })
    }
}

impl fmt::Display for JellyfinPasswordHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}", self.id)?;
        if !self.parameters.is_empty() {
            f.write_str("$")?;
            for (idx, (k, v)) in self.parameters.iter().enumerate() {
                if idx > 0 {
                    f.write_str(",")?;
                }
                write!(f, "{k}={v}")?;
            }
        }
        if !self.salt.is_empty() {
            write!(f, "${}", hex::encode_upper(&self.salt))?;
        }
        if !self.hash.is_empty() {
            write!(f, "${}", hex::encode_upper(&self.hash))?;
        }
        Ok(())
    }
}

fn decode_hex(s: &str) -> Result<Vec<u8>, CryptoError> {
    hex::decode(s).map_err(|e| CryptoError::InvalidHex(e.to_string()))
}

/// Derives key material using RFC 8018 PBKDF2-HMAC-SHA512.
pub fn pbkdf2_hmac_sha512(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    out: &mut [u8],
) -> Result<(), CryptoError> {
    if iterations == 0 {
        return Err(CryptoError::InvalidParameter(
            "PBKDF2 iterations must be >= 1".to_owned(),
        ));
    }
    if out.is_empty() {
        return Ok(());
    }

    type HmacSha512 = Hmac<Sha512>;
    let base_mac = HmacSha512::new_from_slice(password)
        .map_err(|e| CryptoError::InvalidParameter(e.to_string()))?;

    for (block_idx, chunk) in out.chunks_mut(64).enumerate() {
        let block_num = u32::try_from(block_idx + 1)
            .map_err(|_| CryptoError::InvalidParameter("output length too large".to_owned()))?;

        let mut mac = base_mac.clone();
        mac.update(salt);
        mac.update(&block_num.to_be_bytes());
        let mut u = mac.finalize().into_bytes();
        let mut acc = u;

        for _ in 1..iterations {
            let mut mac = base_mac.clone();
            mac.update(&u);
            u = mac.finalize().into_bytes();
            for (a, b) in acc.iter_mut().zip(u.iter()) {
                *a ^= *b;
            }
        }

        chunk.copy_from_slice(&acc[..chunk.len()]);
    }

    Ok(())
}

/// Hashes `password` into a Jellyfin-compatible `$PBKDF2-SHA512$iterations=<N>$<SALT>$<HASH>`
/// record using a 64-byte derived key.
pub fn hash_password_pbkdf2_sha512(
    password: &str,
    salt: &[u8],
    iterations: u32,
) -> Result<JellyfinPasswordHash, CryptoError> {
    let mut derived = vec![0u8; 64];
    pbkdf2_hmac_sha512(password.as_bytes(), salt, iterations, &mut derived)?;
    JellyfinPasswordHash::new(
        "PBKDF2-SHA512",
        derived,
        salt.to_vec(),
        vec![("iterations".to_owned(), iterations.to_string())],
    )
}

/// Verifies `password` against a parsed Jellyfin PBKDF2-SHA512 password hash using
/// constant-time comparison.
pub fn verify_jellyfin_pbkdf2_sha512(
    password: &str,
    stored: &JellyfinPasswordHash,
) -> Result<bool, CryptoError> {
    if !stored.id().eq_ignore_ascii_case("PBKDF2-SHA512") {
        return Err(CryptoError::UnsupportedAlgorithm(stored.id().to_owned()));
    }
    if stored.hash().is_empty() {
        return Err(CryptoError::InvalidFormat("empty hash digest".to_owned()));
    }

    let iterations = match stored.parameter("iterations") {
        Some(raw) => raw.parse::<u32>().map_err(|_| {
            CryptoError::InvalidParameter(format!("invalid iterations value '{raw}'"))
        })?,
        None => DEFAULT_PBKDF2_ITERATIONS,
    };

    let mut derived = vec![0u8; stored.hash().len()];
    pbkdf2_hmac_sha512(password.as_bytes(), stored.salt(), iterations, &mut derived)?;

    Ok(constant_time_eq(&derived, stored.hash()))
}

/// Verifies `password` against either an Argon2id PHC string (`$argon2id$...`) or a
/// Jellyfin PBKDF2-SHA512 hash string (`$PBKDF2-SHA512$...`), always using constant-time
/// digest comparison.
pub fn verify_password(password: &str, stored_hash: &str) -> Result<bool, CryptoError> {
    if stored_hash.is_empty() {
        return Err(CryptoError::EmptyInput);
    }
    if stored_hash.starts_with("$argon2id$") {
        verify_password_argon2id(password, stored_hash)
    } else if stored_hash.starts_with("$PBKDF2-SHA512$") {
        let parsed = JellyfinPasswordHash::parse(stored_hash)?;
        verify_jellyfin_pbkdf2_sha512(password, &parsed)
    } else {
        Err(CryptoError::UnsupportedAlgorithm(
            stored_hash
                .strip_prefix('$')
                .and_then(|s| s.split('$').next())
                .unwrap_or("unknown")
                .to_owned(),
        ))
    }
}

/// Computes the standard IEEE 802.3 CRC-32 checksum (polynomial `0xEDB88320`, reflected).
///
/// Mirrors `MediaBrowser.Common.Crc32.Compute`.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0usize;
        while i < 256 {
            let mut crc = i as u32;
            let mut bit = 0;
            while bit < 8 {
                if (crc & 1) != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
                bit += 1;
            }
            table[i] = crc;
            i += 1;
        }
        table
    };

    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ TABLE[idx];
    }
    !crc
}

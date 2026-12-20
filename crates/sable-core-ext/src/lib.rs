//! Core utilities for Sable: library shuffle, string handling, safe path containment,
//! network/CIDR & reverse-proxy trust checks, password cryptography, and RFC 9110 byte ranges.

pub mod crypto;
pub mod network;
pub mod paths;
pub mod range;
pub mod shuffle;
pub mod strings;

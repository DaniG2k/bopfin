//! Mints and checks Bopfin Supporter Keys, offline.
//!
//! The private key never belongs in the repository: keep it in a file of your own, such as
//! one made with `openssl genpkey -algorithm ED25519 -out ~/.config/bopfin/supporter-signing.pem`.

use std::{path::PathBuf, process::ExitCode};

use anyhow::{Context, bail};
use bopfin_server::supporter::{self, MAX_NAME_CHARS, Payload, SupporterTier};
use clap::{Parser, Subcommand};
use ed25519_dalek::{SigningKey, VerifyingKey};

#[derive(Parser)]
#[command(name = "bopfin-keygen", version, about = "Mint and verify Bopfin Supporter Keys offline")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Sign a new Supporter Key and print it.
    Sign {
        #[arg(long, value_enum)]
        tier: SupporterTier,
        /// The supporter's name, as Bopfin shows it to administrators.
        #[arg(long)]
        name: Option<String>,
        /// The receipt or checkout session the key was issued for.
        #[arg(long)]
        id: Option<String>,
        /// The issue date, YYYY-MM-DD; today when left out.
        #[arg(long)]
        issued: Option<String>,
        /// A PKCS#8 PEM file with the Ed25519 private key.
        #[arg(long, default_value = "~/.config/bopfin/supporter-signing.pem")]
        key_file: String,
        /// The private key's 32-byte seed in hexadecimal. Used instead of the key file.
        #[arg(long = "privkey", env = "BOPFIN_SUPPORTER_PRIVKEY", hide_env_values = true, hide = true)]
        privkey: Option<String>,
    },
    /// Verify a Supporter Key and print what it says.
    Verify {
        key: String,
        /// The public key to verify against, as 64 hexadecimal digits; Bopfin's own by default.
        #[arg(long, value_parser = supporter::parse_pubkey)]
        pubkey: Option<VerifyingKey>,
    },
    /// Print the public key that belongs to a private key.
    Pubkey {
        #[arg(long, default_value = "~/.config/bopfin/supporter-signing.pem")]
        key_file: String,
        #[arg(long = "privkey", env = "BOPFIN_SUPPORTER_PRIVKEY", hide_env_values = true, hide = true)]
        privkey: Option<String>,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Command::Sign { tier, name, id, issued, key_file, privkey } => {
            let key = signing_key(privkey, &key_file)?;
            let name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
            if name.as_ref().is_some_and(|n| n.chars().count() > MAX_NAME_CHARS) {
                bail!("the name must be at most {MAX_NAME_CHARS} characters");
            }
            let issued = issued.unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
            let signed = supporter::sign(&Payload::new(tier, name, issued, id), &key);
            // Never hand out a key that Bopfin would refuse.
            supporter::verify(&signed, &key.verifying_key()).context("the new key does not verify")?;
            println!("{signed}");
        }
        Command::Verify { key, pubkey } => {
            let pubkey = pubkey.unwrap_or_else(supporter::default_pubkey);
            let info = supporter::verify(&key, &pubkey)?.info;
            println!("tier:      {}", info.tier.label());
            println!("name:      {}", info.name.as_deref().unwrap_or("-"));
            println!("issued_at: {}", info.issued_at);
        }
        Command::Pubkey { key_file, privkey } => {
            println!("{}", hex::encode(signing_key(privkey, &key_file)?.verifying_key().to_bytes()));
        }
    }
    Ok(())
}

/// The private key from the environment, or else from the key file.
fn signing_key(hex: Option<String>, key_file: &str) -> anyhow::Result<SigningKey> {
    if let Some(hex) = hex.filter(|h| !h.trim().is_empty()) {
        return supporter::parse_signing_key(&hex).map_err(anyhow::Error::msg).context("BOPFIN_SUPPORTER_PRIVKEY");
    }
    let path = expand_home(key_file);
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    supporter::parse_signing_key(&text).map_err(anyhow::Error::msg).with_context(|| path.display().to_string())
}

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

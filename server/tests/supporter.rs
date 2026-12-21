mod common;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use bopfin_server::{
    state::{AppState, Config},
    supporter::{self, Payload, SupporterTier},
};
use clap::Parser;
use common::Server;
use ed25519_dalek::{Signer, SigningKey};
use reqwest::{Method, header};
use serde_json::{Value, json};

/// A throwaway key pair: the real private key is nowhere near the tests.
fn signer() -> SigningKey {
    SigningKey::from_bytes(&[42; 32])
}

fn pubkey_hex() -> String {
    hex::encode(signer().verifying_key().to_bytes())
}

fn key(tier: SupporterTier, name: Option<&str>) -> String {
    let payload = Payload::new(tier, name.map(Into::into), "2026-12-21".into(), Some("cs_test_secret".into()));
    supporter::sign(&payload, &signer())
}

/// Signs any payload, valid or not, the way a Cloudflare Worker would.
fn sign_json(json: &str, signer: &SigningKey) -> String {
    let signed = format!("BOPFIN-SUP-{}", URL_SAFE_NO_PAD.encode(json));
    format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signer.sign(signed.as_bytes()).to_bytes()))
}

async fn server() -> Server {
    Server::ready(Server::with_args(&["--supporter-pubkey", &pubkey_hex()]).await).await
}

impl Server {
    async fn activate(&self, key: &str) -> (u16, Value) {
        let (status, body) = self.call(Method::PUT, "/settings/supporter", Some(json!({ "key": key }))).await;
        (status.as_u16(), body)
    }

    /// The status as anybody sees it, signed in or not.
    async fn anonymous_status(&self) -> Value {
        self.http.get(format!("{}/api/v1/system/status", self.url)).send().await.unwrap().json().await.unwrap()
    }

    /// A second server on the same data, as after a restart.
    fn reload(&self, pubkey: Option<&str>) -> AppState {
        let data = self.dir.path().join("data");
        let mut args = vec!["bopfin", "--data-dir", data.to_str().unwrap()];
        if let Some(pubkey) = pubkey {
            args.extend(["--supporter-pubkey", pubkey]);
        }
        AppState::new(Config::parse_from(args)).unwrap()
    }
}

#[tokio::test]
async fn keys_are_activated_shown_and_kept() {
    let s = server().await;
    assert_eq!(s.get("/settings").await["supporter"], Value::Null);
    assert_eq!(s.anonymous_status().await["supporter_tier"], Value::Null);

    let individual = key(SupporterTier::Individual, Some("Ada"));
    // Pasted with the whitespace around it.
    let (status, body) = s.activate(&format!("  {individual}\n")).await;
    let info = json!({ "tier": "individual", "name": "Ada", "issued_at": "2026-12-21" });
    assert_eq!((status, &body), (200, &json!({ "supporter": info })));
    let settings = s.get("/settings").await;
    assert_eq!(settings["supporter"], info);
    assert_eq!(s.get("/system/status").await["supporter_tier"], "individual");

    // Nobody sees who supported, or the key itself, through the public status.
    let public = s.anonymous_status().await;
    assert_eq!(public["supporter_tier"], "individual");
    for exposed in [&settings, &public] {
        let text = exposed.to_string();
        assert!(!text.contains("BOPFIN-SUP") && !text.contains("cs_test_secret"), "{text}");
    }
    assert!(!public.to_string().contains("Ada"));
    let conn = s.app.db.conn().unwrap();
    let stored: String =
        conn.query_row("SELECT value FROM settings WHERE key = 'supporter_key'", [], |r| r.get(0)).unwrap();
    assert_eq!(stored, individual);
    drop(conn);

    // Another key replaces it, and other settings leave it alone.
    let server_key = key(SupporterTier::Server, None);
    let (status, body) = s.activate(&server_key).await;
    assert_eq!((status, &body["supporter"]["tier"], &body["supporter"]["name"]), (200, &json!("server"), &Value::Null));
    s.call(Method::PATCH, "/settings", Some(json!({ "server_name": "Den" }))).await;
    assert_eq!(s.get("/settings").await["supporter"]["tier"], "server");
    assert_eq!(s.anonymous_status().await["supporter_tier"], "server");

    // A restart verifies it again.
    let reloaded = s.reload(Some(&pubkey_hex()));
    let settings = reloaded.settings.read().clone();
    assert_eq!(settings.supporter_key.as_deref(), Some(server_key.as_str()));
    assert_eq!(settings.supporter.map(|s| s.tier), Some(SupporterTier::Server));
    // Under another public key it no longer counts, but it is not thrown away either.
    let other = s.reload(None);
    let settings = other.settings.read().clone();
    assert_eq!((settings.supporter_key.as_deref(), settings.supporter), (Some(server_key.as_str()), None));
}

#[tokio::test]
async fn invalid_keys_are_refused() {
    let s = server().await;
    let valid = key(SupporterTier::Individual, Some("Ada"));
    s.activate(&valid).await;

    let (signed, signature) = valid.rsplit_once('.').unwrap();
    let payload = signed.strip_prefix("BOPFIN-SUP-").unwrap();
    let mut json = URL_SAFE_NO_PAD.decode(payload).unwrap();
    let at = json.windows(10).position(|w| w == b"individual").unwrap();
    json.splice(at..at + 10, *b"server    ");
    let tampered_payload = format!("BOPFIN-SUP-{}.{signature}", URL_SAFE_NO_PAD.encode(&json));
    let mut bytes = URL_SAFE_NO_PAD.decode(signature).unwrap();
    bytes[0] ^= 0x80;
    let tampered_signature = format!("{signed}.{}", URL_SAFE_NO_PAD.encode(&bytes));
    let stranger = SigningKey::from_bytes(&[9; 32]);
    let wrong_pubkey =
        supporter::sign(&Payload::new(SupporterTier::Server, None, "2026-12-21".into(), None), &stranger);
    let id = "x".repeat(supporter::MAX_PAYLOAD_BYTES);
    let oversized = sign_json(&format!(r#"{{"v":1,"t":"server","i":"2026-12-21","id":"{id}"}}"#), &signer());

    for bad in [
        tampered_payload,
        tampered_signature,
        wrong_pubkey,
        valid.replacen("BOPFIN-SUP-", "BOPFIN-KEY-", 1),
        valid.trim_start_matches("BOPFIN-SUP-").to_owned(),
        sign_json(r#"{"v":2,"t":"server","i":"2026-12-21"}"#, &signer()),
        sign_json(r#"{"v":1,"t":"lifetime","i":"2026-12-21"}"#, &signer()),
        oversized,
        String::new(),
        "BOPFIN-SUP-".repeat(200),
    ] {
        let (status, body) = s.activate(&bad).await;
        assert_eq!((status, &body["error"]["code"]), (400, &json!("invalid_supporter_key")), "{bad}: {body}");
        assert!(body["error"]["message"].is_string());
    }
    s.fails(Method::PUT, "/settings/supporter", Some(json!({})), 400, "bad_request").await;
    // The key that was active stays active.
    assert_eq!(s.get("/settings").await["supporter"]["name"], "Ada");
}

#[tokio::test]
async fn keys_are_removed() {
    let s = server().await;
    s.activate(&key(SupporterTier::Server, Some("Ada"))).await;
    for _ in 0..2 {
        let response = s.request(Method::DELETE, "/settings/supporter").send().await.unwrap();
        assert_eq!(response.status(), 204);
        assert_eq!(s.get("/settings").await["supporter"], Value::Null);
        assert_eq!(s.anonymous_status().await["supporter_tier"], Value::Null);
    }
    assert_eq!(s.reload(Some(&pubkey_hex())).settings.read().supporter_key, None);
}

#[tokio::test]
async fn only_administrators_manage_keys() {
    let mut s = server().await;
    let member = s.member().await.token;
    let body = json!({ "key": key(SupporterTier::Individual, None) });
    let admin = std::mem::replace(&mut s.token, member);
    s.fails(Method::PUT, "/settings/supporter", Some(body.clone()), 403, "forbidden").await;
    s.fails(Method::DELETE, "/settings/supporter", None, 403, "forbidden").await;
    s.token.clear();
    s.fails(Method::PUT, "/settings/supporter", Some(body.clone()), 401, "unauthorized").await;
    s.fails(Method::DELETE, "/settings/supporter", None, 401, "unauthorized").await;

    // Another website cannot activate a key with the administrator's session cookie.
    let cross_site = s
        .http
        .put(format!("{}/api/v1/settings/supporter", s.url))
        .header(header::COOKIE, format!("bopfin_session={admin}"))
        .header("sec-fetch-site", "cross-site")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(cross_site.status(), 403);
    s.token = admin;
    assert_eq!(s.get("/settings").await["supporter"], Value::Null);
}

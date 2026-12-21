//! LiveKit glue without the LiveKit SDK: mint join tokens and verify webhooks.
//!
//! Setup: run a LiveKit server, then set in `.env`
//!   LIVEKIT_URL=wss://lk.example.com        (what the *client* connects to)
//!   LIVEKIT_API_KEY=...   LIVEKIT_API_SECRET=...
//! and point LiveKit's `webhook:` config at `POST /api/v1/voice/webhook`.
use std::{collections::HashSet, sync::OnceLock};

use base64::{engine::general_purpose::STANDARD, Engine};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
pub struct LiveKitConfig {
    pub url: String,
    pub api_key: String,
    pub api_secret: String,
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

/// None when voice isn't configured (the endpoints then answer 503 instead of crashing).
pub fn config() -> Option<&'static LiveKitConfig> {
    static CFG: OnceLock<Option<LiveKitConfig>> = OnceLock::new();
    CFG.get_or_init(|| {
        Some(LiveKitConfig {
            url: env("LIVEKIT_URL")?,
            api_key: env("LIVEKIT_API_KEY")?,
            api_secret: env("LIVEKIT_API_SECRET")?,
        })
    })
    .as_ref()
}

#[derive(Serialize)]
struct VideoGrant<'a> {
    room: &'a str,
    #[serde(rename = "roomJoin")]
    room_join: bool,
    #[serde(rename = "canPublish")]
    can_publish: bool,
    #[serde(rename = "canSubscribe")]
    can_subscribe: bool,
    #[serde(rename = "canPublishData")]
    can_publish_data: bool,
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    sub: &'a str, // the participant identity: we use the user id
    name: &'a str,
    nbf: u64,
    exp: u64,
    video: VideoGrant<'a>,
}

/// A token that lets `identity` join exactly one room (we use the voice channel's id as the room name).
pub fn mint_token(
    cfg: &LiveKitConfig,
    identity: &str,
    name: &str,
    room: &str,
    now_secs: u64,
    ttl_secs: u64,
) -> Result<String, jsonwebtoken::errors::Error> {
    let claims = Claims {
        iss: &cfg.api_key,
        sub: identity,
        name,
        nbf: now_secs,
        exp: now_secs + ttl_secs,
        video: VideoGrant {
            room,
            room_join: true,
            can_publish: true,
            can_subscribe: true,
            can_publish_data: true,
        },
    };
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(cfg.api_secret.as_bytes()),
    )
}

#[derive(Deserialize)]
struct WebhookClaims {
    sha256: Option<String>,
}

/// LiveKit signs each webhook: the `Authorization` header is a JWT (signed with your API secret,
/// issued by your API key) whose `sha256` claim is the base64 SHA-256 of the raw request body.
pub fn verify_webhook(cfg: &LiveKitConfig, auth_header: &str, body: &[u8]) -> bool {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_issuer(&[cfg.api_key.as_str()]);
    validation.required_spec_claims = HashSet::new(); // validate `exp` if present, don't demand it
    let Ok(data) = decode::<WebhookClaims>(
        auth_header.trim(),
        &DecodingKey::from_secret(cfg.api_secret.as_bytes()),
        &validation,
    ) else {
        return false;
    };
    let expected = STANDARD.encode(Sha256::digest(body));
    data.claims.sha256.as_deref() == Some(expected.as_str())
}

#[derive(Debug, Deserialize)]
pub struct WebhookEvent {
    pub event: String,
    pub room: Option<WebhookRoom>,
    pub participant: Option<WebhookParticipant>,
}

#[derive(Debug, Deserialize)]
pub struct WebhookRoom {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct WebhookParticipant {
    pub identity: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> LiveKitConfig {
        LiveKitConfig { url: "ws://x".into(), api_key: "devkey".into(), api_secret: "secret-secret-secret-secret-1234".into() }
    }

    #[test]
    fn webhook_roundtrip_and_tamper() {
        let c = cfg();
        let body = br#"{"event":"room_started"}"#;
        #[derive(Serialize)]
        struct W<'a> { iss: &'a str, sha256: String }
        let tok = encode(
            &Header::new(Algorithm::HS256),
            &W { iss: "devkey", sha256: STANDARD.encode(Sha256::digest(body)) },
            &EncodingKey::from_secret(c.api_secret.as_bytes()),
        )
        .unwrap();
        assert!(verify_webhook(&c, &tok, body));
        assert!(!verify_webhook(&c, &tok, br#"{"event":"room_finished"}"#), "body changed");
        let other = LiveKitConfig { api_secret: "different-secret-different-secret".into(), ..c };
        assert!(!verify_webhook(&other, &tok, body), "wrong secret");
    }

    #[test]
    fn token_has_expected_claims() {
        let c = cfg();
        let t = mint_token(&c, "user-1", "Sakana", "room-1", 1_000, 60).unwrap();
        let mut v = Validation::new(Algorithm::HS256);
        v.validate_exp = false;
        v.validate_nbf = false;
        let d = decode::<serde_json::Value>(&t, &DecodingKey::from_secret(c.api_secret.as_bytes()), &v).unwrap();
        assert_eq!(d.claims["sub"], "user-1");
        assert_eq!(d.claims["iss"], "devkey");
        assert_eq!(d.claims["video"]["room"], "room-1");
        assert_eq!(d.claims["video"]["roomJoin"], true);
        assert_eq!(d.claims["exp"], 1_060);
    }
}

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

const COOKIE_NAME: &str = "fablab_session";
const SESSION_TTL_MS: i64 = 8 * 60 * 60 * 1000;

fn secret() -> Vec<u8> {
    std::env::var("SESSION_SECRET")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "dev-only-insecure-secret-change-me".to_string())
        .into_bytes()
}

pub fn is_production() -> bool {
    std::env::var("NODE_ENV").ok().as_deref() == Some("production")
        || std::env::var("VERCEL").is_ok()
}

fn hmac_base64(body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(&secret()).expect("hmac key");
    mac.update(body.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

pub fn password_version(user: &Value) -> String {
    let hash = user
        .get("passwordHash")
        .and_then(Value::as_str)
        .unwrap_or("");
    hmac_base64(hash).chars().take(16).collect()
}

fn sign(payload: &Value) -> String {
    let body = URL_SAFE_NO_PAD.encode(serde_json::to_vec(payload).expect("payload json"));
    let signature = hmac_base64(&body);
    format!("{body}.{signature}")
}

pub fn verify(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let body = parts.next()?;
    let signature = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let expected = hmac_base64(body);
    if signature.as_bytes().len() != expected.as_bytes().len() {
        return None;
    }
    let mut diff = 0u8;
    for (a, b) in signature.as_bytes().iter().zip(expected.as_bytes()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return None;
    }
    let payload: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).ok()?).ok()?;
    let uid = payload.get("uid")?.as_str()?;
    if uid.is_empty() {
        return None;
    }
    let exp = payload.get("exp")?.as_i64()?;
    if exp < crate::dates::now_ms() {
        return None;
    }
    Some(payload)
}

fn is_production_cookie() -> bool {
    is_production()
}

pub fn create_session_cookie(user: &Value) -> String {
    let payload = json!({
        "uid": user.get("id").and_then(Value::as_str).unwrap_or(""),
        "role": user.get("role").and_then(Value::as_str).unwrap_or(""),
        "pv": password_version(user),
        "exp": crate::dates::now_ms() + SESSION_TTL_MS
    });
    let mut parts = vec![
        format!("{COOKIE_NAME}={}", sign(&payload)),
        "HttpOnly".to_string(),
        "Path=/".to_string(),
        "SameSite=Lax".to_string(),
        format!("Max-Age={}", SESSION_TTL_MS / 1000),
    ];
    if is_production_cookie() {
        parts.push("Secure".to_string());
    }
    parts.join("; ")
}

pub fn clear_session_cookie() -> String {
    let mut parts = vec![
        format!("{COOKIE_NAME}="),
        "HttpOnly".to_string(),
        "Path=/".to_string(),
        "SameSite=Lax".to_string(),
        "Max-Age=0".to_string(),
    ];
    if is_production_cookie() {
        parts.push("Secure".to_string());
    }
    parts.join("; ")
}

pub fn read_session_token(cookie_header: Option<&str>) -> Option<String> {
    let header = cookie_header?;
    for part in header.split(';') {
        let Some(index) = part.find('=') else {
            continue;
        };
        if part[..index].trim() != COOKIE_NAME {
            continue;
        }
        let value = part[index + 1..].trim();
        return Some(
            percent_encoding::percent_decode_str(value)
                .decode_utf8()
                .map(|decoded| decoded.into_owned())
                .unwrap_or_else(|_| value.to_string()),
        );
    }
    None
}

fn scrypt_params() -> scrypt::Params {
    scrypt::Params::new(14, 8, 1, 64).expect("scrypt params")
}

pub fn hash_password(password: &str) -> String {
    let mut salt_bytes = [0u8; 16];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut salt_bytes);
    let salt = hex::encode(salt_bytes);
    let mut out = [0u8; 64];
    scrypt::scrypt(password.as_bytes(), salt.as_bytes(), &scrypt_params(), &mut out)
        .expect("scrypt");
    format!("{}:{}", salt, hex::encode(out))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let Some((salt, hash)) = stored.split_once(':') else {
        return false;
    };
    let Ok(expected) = hex::decode(hash) else {
        return false;
    };
    let mut actual = vec![0u8; expected.len()];
    if scrypt::scrypt(
        password.as_bytes(),
        salt.as_bytes(),
        &scrypt_params(),
        &mut actual,
    )
    .is_err()
    {
        return false;
    }
    if expected.len() != actual.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in expected.iter().zip(actual.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

use axum::http::HeaderMap;
use hmac::Hmac;
use pbkdf2::pbkdf2;
use rand::RngCore;
use sha2::{Digest, Sha256};

pub const PBKDF2_ITERATIONS: u32 = 100_000;
pub const SALT_LEN: usize = 16;
pub const HASH_LEN: usize = 32;
pub const SESSION_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000; // 30 days
pub const RESET_TTL_MS: i64 = 60 * 60 * 1000; // 1 hour

pub fn hash_password(password: &str) -> (String, String) {
    let mut salt = [0u8; SALT_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    let hash = derive_pbkdf2(password, &salt);
    (hex::encode(hash), hex::encode(salt))
}

pub fn verify_password(password: &str, stored_hash_hex: &str, stored_salt_hex: &str) -> bool {
    let Ok(salt) = hex::decode(stored_salt_hex) else {
        return false;
    };
    let Ok(expected) = hex::decode(stored_hash_hex) else {
        return false;
    };
    if expected.len() != HASH_LEN {
        return false;
    }
    let derived = derive_pbkdf2(password, &salt);
    constant_time_eq(&derived, &expected)
}

fn derive_pbkdf2(password: &str, salt: &[u8]) -> [u8; HASH_LEN] {
    let mut out = [0u8; HASH_LEN];
    let _ = pbkdf2::<Hmac<Sha256>>(password.as_bytes(), salt, PBKDF2_ITERATIONS, &mut out);
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn generate_token_32() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    for val in headers.get_all(axum::http::header::COOKIE) {
        let Ok(s) = val.to_str() else {
            continue;
        };
        for part in s.split(';') {
            let trimmed = part.trim();
            if let Some(token) = trimmed.strip_prefix("session=") {
                let token = token.trim();
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

pub fn session_set_cookie_header(token: &str) -> String {
    let max_age_secs = SESSION_TTL_MS / 1000;
    format!(
        "session={}; HttpOnly; SameSite=Lax; Path=/; Max-Age={}",
        token, max_age_secs
    )
}

pub fn session_clear_cookie_header() -> &'static str {
    "session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_hash_and_verify() {
        let (hash, salt) = hash_password("rahasia12345");
        assert_eq!(salt.len(), SALT_LEN * 2);
        assert_eq!(hash.len(), HASH_LEN * 2);
        assert!(verify_password("rahasia12345", &hash, &salt));
        assert!(!verify_password("salah123456", &hash, &salt));
    }
}

//! Argon2id password and PIN hashes (SEC-002). Lives here, not in `sl-app`, so
//! the application layer stays pure (backend plan §4.4).

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};

/// Hash a secret to a PHC string (`$argon2id$…`) with a random salt.
pub fn hash_secret(secret: &str) -> std::result::Result<String, String> {
    Argon2::default()
        .hash_password(secret.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| e.to_string())
}

/// Whether `secret` matches a stored PHC string.
#[must_use]
pub fn verify_secret(secret: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(secret.as_bytes(), &hash)
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_002_secret_is_stored_as_argon2id() {
        let hash = hash_secret("4321").unwrap();
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(!hash.contains("4321$"));
        assert!(verify_secret("4321", &hash));
        assert!(!verify_secret("4322", &hash));
    }
}

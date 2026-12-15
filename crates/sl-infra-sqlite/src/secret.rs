//! Argon2id password and PIN hashes (SEC-002). Lives here, not in `sl-app`, so
//! the application layer stays pure (backend plan §4.4). Also the random
//! source for tokens and recovery codes.

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{IdGen, SecretHasher};

/// The [`SecretHasher`] port: Argon2id with the crate defaults.
#[derive(Debug, Default, Clone, Copy)]
pub struct Argon2Hasher;

impl SecretHasher for Argon2Hasher {
    fn hash(&self, secret: &str) -> AppResult<String> {
        hash_secret(secret).map_err(|e| AppError::internal(format!("argon2: {e}")))
    }

    fn verify(&self, secret: &str, stored: &str) -> bool {
        verify_secret(secret, stored)
    }
}

/// The [`IdGen`] port: bytes from the operating system's random source.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsRandom;

impl IdGen for OsRandom {
    fn random_bytes(&self, n: usize) -> AppResult<Vec<u8>> {
        let mut buf = vec![0u8; n];
        getrandom::fill(&mut buf).map_err(|e| AppError::internal(format!("random: {e}")))?;
        Ok(buf)
    }
}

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

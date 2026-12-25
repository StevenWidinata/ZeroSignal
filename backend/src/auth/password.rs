use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

use crate::error::{AppError, AppResult};

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("hash error: {e}")))?
        .to_string();
    Ok(hash)
}

/// Longest new password allowed (the hash is slow on purpose; huge inputs
/// would let anyone tie up the server).
pub const MAX_PASSWORD_CHARS: usize = 128;
/// Longest password a login or check will even try (older accounts were
/// made before the cap above).
pub const MAX_CHECKED_PASSWORD_BYTES: usize = 1024;

/// Spend the same time as checking a real password, so a login for a name
/// that doesn't exist answers as slowly as a wrong password.
pub fn burn_time(password: &str) {
    static DUMMY: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    if let Some(hash) = DUMMY.get_or_init(|| hash_password("not-a-real-password").ok()) {
        let _ = verify_password(password, hash);
    }
}

pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
    if password.len() > MAX_CHECKED_PASSWORD_BYTES {
        return Ok(false);
    }
    let parsed = PasswordHash::new(hash)
        .map_err(|e| AppError::Internal(anyhow::anyhow!("parse hash error: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

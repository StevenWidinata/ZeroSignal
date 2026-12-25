use crate::auth::limits::AuthLimits;
use crate::config::Config;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    /// Rate limits for guests, logins, sign-ups and password checks (in memory).
    pub limits: Arc<AuthLimits>,
}

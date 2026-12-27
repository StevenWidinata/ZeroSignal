use crate::auth::limits::AuthLimits;
use crate::config::Config;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    /// Rate limits for guests, logins, sign-ups and password checks (in memory).
    pub limits: Arc<AuthLimits>,
    /// The id of each online room that just changed, so a `GET` waiting on
    /// this server answers at once instead of at its next database poll.
    pub room_news: broadcast::Sender<Uuid>,
}

mod achievements;
mod brick_breaker;
mod sling_squad;
mod snake_signal;
mod auth;
mod birds;
mod birds_api;
mod character;
mod checkers;
mod block_drop;
mod chess;
mod config;
mod connect_four;
mod daily;
mod daily_login;
mod db;
mod echo_rally;
mod economy;
mod error;
mod game_2048;
mod games;
mod memory;
mod minefield;
mod online;
mod physics;
mod pixel_picross;
mod quests;
mod rng;
mod scores;
mod signal_flap;
mod sonar;
mod state;
mod stats;
mod sudoku;
mod tic_tac_toe;
mod weekly;
mod whack_a_mole;

use axum::routing::{get, post, put};
use axum::Router;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::connect_four::api as cf;
use crate::state::AppState;
use crate::tic_tac_toe::api as ttt;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let config = Config::from_env()?;
    let pool = db::connect(&config.database_url, config.db_max_connections).await?;
    db::run_migrations(&pool).await?;
    tracing::info!("migrations applied");

    let cors = CorsLayer::new()
        .allow_origin(config::cors_origins(&config.cors_origin))
        .allow_methods(Any)
        .allow_headers(Any);

    // Delete guests nobody has used for 30 days (now, then daily).
    auth::guest::spawn_cleanup(pool.clone());

    let state = AppState {
        pool,
        config: Arc::new(config.clone()),
        limits: Arc::new(auth::limits::AuthLimits::default()),
        room_news: tokio::sync::broadcast::channel(256).0,
    };

    let app = Router::new()
        .route("/health", get(health))
        // Daily housekeeping, called by the host's cron job with a secret.
        .route("/api/internal/cleanup", get(auth::guest::cron_cleanup))
        .route("/api/auth/register", post(auth::handlers::register))
        .route("/api/auth/login", post(auth::handlers::login))
        .route("/api/auth/guest", post(auth::guest::create))
        .route("/api/me", get(auth::handlers::me))
        // Account settings (registered players only).
        .route("/api/me/account", get(auth::account::get_account))
        .route("/api/me/password", put(auth::account::change_password))
        .route("/api/me/email", put(auth::account::change_email))
        .route("/api/me/username", put(auth::account::change_username))
        .route("/api/me/delete", post(auth::account::request_delete))
        // Settings synced to the account, and privacy switches.
        .route("/api/me/settings", get(auth::prefs::get_prefs).put(auth::prefs::put_settings))
        .route("/api/me/privacy", put(auth::prefs::put_privacy))
        .route("/api/me/wallet", get(economy::wallet))
        .route("/api/me/stats", get(stats::my_stats))
        // Weekly prizes for last week's top 3 on each board.
        .route("/api/me/weekly-prizes", get(weekly::list))
        .route("/api/me/weekly-prizes/claim", post(weekly::claim))
        // Daily login streak reward.
        .route("/api/me/daily-login", get(daily_login::status))
        .route("/api/me/daily-login/claim", post(daily_login::claim))
        // Daily quests.
        .route("/api/me/quests", get(quests::api::get_quests))
        .route("/api/me/quests/:slot/claim", post(quests::api::claim))
        .route("/api/me/quests/:slot/reroll", post(quests::api::reroll))
        // Achievements (claim pays coins + XP + a title).
        .route("/api/me/achievements", get(achievements::list))
        .route("/api/me/achievements/:id/claim", post(achievements::claim))
        // Character, outfits, shop and public profiles.
        .route("/api/me/character", get(character::api::get_character))
        .route("/api/me/character/loadout", put(character::api::put_loadout))
        .route("/api/me/character/presets/:slot_no", put(character::api::put_preset))
        .route("/api/shop/buy", post(character::api::buy))
        .route("/api/shop/mystery-box", post(character::api::mystery_box))
        .route("/api/shop/wheel", post(character::api::wheel))
        .route("/api/users/:username/profile", get(character::api::public_profile))
        // Tic-Tac-Toe: server-run AI matches, boards/faces, private photo face.
        .route("/api/games/tic-tac-toe/matches", post(ttt::create_match))
        .route("/api/games/tic-tac-toe/matches/active", get(ttt::active_match))
        .route("/api/games/tic-tac-toe/matches/:id/move", post(ttt::play_move))
        .route("/api/games/tic-tac-toe/matches/:id/undo", post(ttt::undo_move))
        .route("/api/games/tic-tac-toe/matches/:id/next", post(ttt::next_game))
        .route("/api/games/tic-tac-toe/matches/:id/forfeit", post(ttt::forfeit_match))
        .route("/api/games/tic-tac-toe/collection", get(ttt::get_collection))
        .route("/api/games/tic-tac-toe/buy", post(ttt::buy))
        .route("/api/games/tic-tac-toe/spins", post(ttt::spin))
        .route(
            "/api/me/photo",
            get(tic_tac_toe::photo::get_photo)
                .put(tic_tac_toe::photo::put_photo)
                .delete(tic_tac_toe::photo::delete_photo),
        )
        // Platform: game catalog + per-game leaderboards/history.
        .route("/api/games", get(games::list))
        .route("/api/games/:game_id/leaderboard", get(scores::leaderboard))
        .route("/api/games/:game_id/scores/me", get(scores::my_scores))
        // Per-game authoritative score submission.
        .route("/api/games/sling-squad/scores", post(scores::submit_sling_squad))
        .route("/api/games/sling-squad/birds", get(birds_api::list))
        .route("/api/games/sling-squad/levels", get(sling_squad::progress))
        // Connect Four: server-authoritative AI matches + skins.
        .route("/api/games/connect-four/matches", post(cf::create_match))
        .route("/api/games/connect-four/matches/active", get(cf::active_match))
        .route("/api/games/connect-four/matches/:id/move", post(cf::play_move))
        .route("/api/games/connect-four/matches/:id/undo", post(cf::undo_move))
        .route("/api/games/connect-four/matches/:id/next", post(cf::next_game))
        .route("/api/games/connect-four/matches/:id/forfeit", post(cf::forfeit_match))
        // Whack-a-Mole: seeded runs, scored by replaying the taps.
        .route("/api/games/whack-a-mole/runs", post(whack_a_mole::api::start))
        .route("/api/games/whack-a-mole/runs/:id/finish", post(whack_a_mole::api::finish))
        .route("/api/games/whack-a-mole/collection", get(whack_a_mole::api::collection))
        .route("/api/games/whack-a-mole/buy", post(whack_a_mole::api::buy))
        // Minefield: the server holds the mines and opens cells for you.
        .route("/api/games/minefield/games", post(minefield::api::create))
        .route("/api/games/minefield/games/active", get(minefield::api::active))
        .route("/api/games/minefield/games/:id/reveal", post(minefield::api::reveal))
        .route("/api/games/minefield/games/:id/chord", post(minefield::api::chord))
        .route("/api/games/minefield/games/:id/hint", post(minefield::api::hint))
        .route("/api/games/minefield/games/:id/forfeit", post(minefield::api::forfeit))
        // 2048: seeded runs, saved as you play, scored by replaying the moves.
        .route("/api/games/2048/runs", post(game_2048::api::start))
        .route("/api/games/2048/runs/active", get(game_2048::api::active))
        .route("/api/games/2048/runs/:id/save", post(game_2048::api::save))
        .route("/api/games/2048/runs/:id/finish", post(game_2048::api::finish))
        // Online play: two devices, one room code, every move checked here.
        .route("/api/rooms", post(online::api::create))
        .route("/api/rooms/leaderboard", get(online::api::leaderboard))
        .route("/api/rooms/:code", get(online::api::get))
        .route("/api/rooms/:code/join", post(online::api::join))
        .route("/api/rooms/:code/move", post(online::api::make_move))
        .route("/api/rooms/:code/next", post(online::api::next_game))
        .route("/api/rooms/:code/emote", post(online::api::emote))
        .route("/api/rooms/:code/leave", post(online::api::leave))
        .route("/api/rooms/:code/rematch", post(online::api::rematch))
        .route("/api/rooms/:code/draw", post(online::api::draw))
        .route("/api/rooms/:code/fleet", post(online::api::fleet))
        .route("/api/rooms/:code/kit", post(online::api::kit))
        .route("/api/rooms/:code/signal", post(online::api::signal))
        .route("/api/rooms/:code/score", post(online::api::score))
        // Chess vs Zero-Bot: the server checks every move and replies.
        .route("/api/games/chess/games", post(chess::api::create))
        .route("/api/games/chess/games/active", get(chess::api::active))
        .route("/api/games/chess/games/:id/move", post(chess::api::make_move))
        .route("/api/games/chess/games/:id/undo", post(chess::api::undo))
        .route("/api/games/chess/games/:id/resign", post(chess::api::resign))
        .route("/api/games/chess/collection", get(chess::api::collection))
        .route("/api/games/chess/buy", post(chess::api::buy))
        .route("/api/games/snake-signal/runs", post(snake_signal::api::start))
        .route("/api/games/snake-signal/runs/:id/finish", post(snake_signal::api::finish))
        .route("/api/games/snake-signal/collection", get(snake_signal::api::collection))
        .route("/api/games/snake-signal/buy", post(snake_signal::api::buy))
        .route("/api/games/brick-breaker/runs", post(brick_breaker::api::start))
        .route("/api/games/brick-breaker/runs/:id/finish", post(brick_breaker::api::finish))
        .route("/api/games/brick-breaker/levels", get(brick_breaker::api::progress))
        .route("/api/games/brick-breaker/collection", get(brick_breaker::api::collection))
        .route("/api/games/brick-breaker/buy", post(brick_breaker::api::buy))
        .route("/api/games/signal-flap/runs", post(signal_flap::api::start))
        .route("/api/games/signal-flap/runs/:id/finish", post(signal_flap::api::finish))
        .route("/api/games/signal-flap/collection", get(signal_flap::api::collection))
        .route("/api/games/signal-flap/buy", post(signal_flap::api::buy))
        .route("/api/games/echo-rally/matches", post(echo_rally::api::start))
        .route("/api/games/echo-rally/matches/:id/finish", post(echo_rally::api::finish))
        .route("/api/games/echo-rally/collection", get(echo_rally::api::collection))
        .route("/api/games/echo-rally/buy", post(echo_rally::api::buy))
        .route("/api/games/memory-match/bot", post(memory::bot_api::start))
        .route("/api/games/memory-match/bot/active", get(memory::bot_api::active))
        .route("/api/games/memory-match/bot/:id/move", post(memory::bot_api::make_move))
        .route("/api/games/memory-match/bot/:id/resign", post(memory::bot_api::resign))
        .route("/api/games/checkers/games", post(checkers::api::create))
        .route("/api/games/checkers/games/active", get(checkers::api::active))
        .route("/api/games/checkers/games/:id/move", post(checkers::api::make_move))
        .route("/api/games/checkers/games/:id/undo", post(checkers::api::undo))
        .route("/api/games/checkers/games/:id/resign", post(checkers::api::resign))
        .route("/api/games/checkers/collection", get(checkers::api::collection))
        .route("/api/games/checkers/buy", post(checkers::api::buy))
        .route("/api/games/sudoku/games", post(sudoku::api::create))
        .route("/api/games/sudoku/games/active", get(sudoku::api::active))
        .route("/api/games/sudoku/games/:id/save", post(sudoku::api::save_grid))
        .route("/api/games/sudoku/games/:id/check", post(sudoku::api::check))
        .route("/api/games/sudoku/games/:id/hint", post(sudoku::api::hint))
        .route("/api/games/sudoku/games/:id/give-up", post(sudoku::api::give_up))
        .route("/api/games/sudoku/collection", get(sudoku::api::collection))
        .route("/api/games/sudoku/buy", post(sudoku::api::buy))
        .route("/api/games/pixel-picross/games", post(pixel_picross::api::create))
        .route("/api/games/pixel-picross/games/active", get(pixel_picross::api::active))
        .route("/api/games/pixel-picross/games/:id/finish", post(pixel_picross::api::finish))
        .route("/api/games/pixel-picross/games/:id/give-up", post(pixel_picross::api::give_up))
        .route("/api/games/pixel-picross/campaign", get(pixel_picross::api::campaign))
        .route("/api/games/pixel-picross/collection", get(pixel_picross::api::collection))
        .route("/api/games/pixel-picross/buy", post(pixel_picross::api::buy))
        .route("/api/games/block-drop/runs", post(block_drop::api::start))
        .route(
            "/api/games/block-drop/runs/:id/finish",
            post(block_drop::api::finish).layer(axum::extract::DefaultBodyLimit::max(block_drop::api::FINISH_BODY_LIMIT)),
        )
        .route("/api/games/block-drop/collection", get(block_drop::api::collection))
        .route("/api/games/block-drop/buy", post(block_drop::api::buy))
        .route("/api/games/memory-match/collection", get(memory::api::collection))
        .route("/api/games/memory-match/buy", post(memory::api::buy))
        .route("/api/games/sonar/games", post(sonar::api::create))
        .route("/api/games/sonar/games/active", get(sonar::api::active))
        .route("/api/games/sonar/games/:id/fire", post(sonar::api::fire))
        .route("/api/games/sonar/games/:id/resign", post(sonar::api::resign))
        .route("/api/games/sonar/collection", get(sonar::api::collection))
        .route("/api/games/sonar/campaign", get(sonar::campaign::get))
        .route("/api/games/sonar/workshop", get(sonar::workshop::get))
        .route("/api/games/sonar/workshop/upgrade", post(sonar::workshop::upgrade))
        .route("/api/games/sonar/buy", post(sonar::api::buy))
        .route("/api/games/connect-four/skins", get(cf::list_skins))
        .route("/api/games/connect-four/spins", post(cf::spin))
        // Legacy aliases (Sling Squad) for older clients.
        .route("/api/scores", post(scores::submit_sling_squad))
        .route("/api/scores/leaderboard", get(scores::legacy_leaderboard))
        .route("/api/scores/me", get(scores::legacy_my_scores))
        .route("/api/birds", get(birds_api::list))
        .layer(cors)
        .layer(axum::middleware::map_response(security_headers))
        // A bug that panics answers 500 (and is logged) instead of
        // dropping the connection.
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(panic_response))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&config.server_addr).await?;
    tracing::info!("listening on {}", config.server_addr);
    // Connect info gives the client's IP to the guest rate limit.
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await?;
    Ok(())
}

async fn health() -> &'static str {
    "ok"
}

fn panic_response(err: Box<dyn std::any::Any + Send + 'static>) -> axum::response::Response {
    let msg = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&str>().copied())
        .unwrap_or("unknown");
    tracing::error!("handler panicked: {msg}");
    use axum::response::IntoResponse;
    (
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        axum::Json(serde_json::json!({ "error": "internal error" })),
    )
        .into_response()
}

/// API answers are data, never pages: browsers mustn't sniff them into
/// HTML, frame them or run anything in them.
async fn security_headers(mut res: axum::response::Response) -> axum::response::Response {
    use axum::http::header::{self, HeaderValue};
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'"));
    res
}

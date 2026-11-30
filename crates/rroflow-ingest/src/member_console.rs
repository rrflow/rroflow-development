//! React-owned member management; generated assets originate in console/src.
mod routes;
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
pub(crate) use routes::routes;

pub(crate) async fn page(State(st): State<AppState>) -> impl IntoResponse {
    (
        [
            ("content-type", "text/html; charset=utf-8"),
            (
                "content-security-policy",
                "default-src 'self'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
            ),
            ("x-content-type-options", "nosniff"),
            ("cache-control", "no-store"),
        ],
        st.brand.member.clone(),
    )
}
pub(crate) async fn script() -> impl IntoResponse {
    (
        [
            ("content-type", "text/javascript; charset=utf-8"),
            ("x-content-type-options", "nosniff"),
        ],
        include_str!("member-console/app.js"),
    )
}
pub(crate) async fn style() -> impl IntoResponse {
    (
        [
            ("content-type", "text/css; charset=utf-8"),
            ("x-content-type-options", "nosniff"),
        ],
        include_str!("member-console/index.css"),
    )
}

/// Screens the console loads on demand. `scripts/export-member-console.mjs` refuses a build
/// whose chunks are not all listed here.
const CHUNKS: &[(&str, &str)] = &[(
    "settings-page.js",
    include_str!("member-console/settings-page.js"),
)];

pub(crate) async fn chunk(Path(file): Path<String>) -> Response {
    match CHUNKS.iter().find(|(name, _)| *name == file) {
        Some((_, body)) => (
            [
                ("content-type", "text/javascript; charset=utf-8"),
                ("x-content-type-options", "nosniff"),
            ],
            *body,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

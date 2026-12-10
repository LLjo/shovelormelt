pub mod engine;
pub mod weather;

use serde_json::{json, Value};
use worker::{event, Context, Env, Request, Response, Result, Router};

/// Body returned by `GET /health`.
pub fn health_body() -> Value {
    json!({ "ok": true })
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    Router::new()
        .get("/health", |_, _| Response::from_json(&health_body()))
        .run(req, env)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_body_is_ok_true() {
        assert_eq!(health_body().to_string(), r#"{"ok":true}"#);
    }
}

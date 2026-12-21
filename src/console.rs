use crate::app::{App, Command};
use anyhow::Result;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use include_dir::{Dir, include_dir};
use std::sync::Arc;
use tokio::{net::TcpListener, sync::Notify};

static UI: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web/dist");

#[derive(Clone)]
struct Control {
    app: Arc<App>,
    host: String,
    authorization: String,
    quit: Arc<Notify>,
}
pub struct Console {
    pub url: String,
    listener: TcpListener,
    control: Control,
}
impl Console {
    pub async fn bind(app: Arc<App>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let host = listener.local_addr()?.to_string();
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(|e| anyhow::anyhow!("{e}"))?;
        let token = hex::encode(secret);
        let url = format!("http://{host}/#{token}");
        Ok(Self {
            url,
            listener,
            control: Control {
                host,
                app,
                authorization: format!("Bearer {token}"),
                quit: Arc::new(Notify::new()),
            },
        })
    }
    pub async fn run(self) -> Result<()> {
        let app = self.control.app.clone();
        let quit = self.control.quit.clone();
        let router = Router::new()
            .fallback(handle)
            .layer(DefaultBodyLimit::max(4096))
            .with_state(self.control);
        let result = axum::serve(self.listener, router)
            .with_graceful_shutdown(async move {
                tokio::select! {_=quit.notified()=>{},_=tokio::signal::ctrl_c()=>{}}
            })
            .await;
        app.stop();
        result?;
        Ok(())
    }
}

async fn handle(
    State(c): State<Control>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> Response {
    let mut response = respond(c, headers, method, uri, body).await;
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    h.insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        concat!(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; object-src 'none'; ",
            "base-uri 'none'; frame-ancestors 'none'; form-action 'self'"
        )
        .parse()
        .unwrap(),
    );
    response
}

async fn respond(
    c: Control,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> Response {
    if !headers
        .get(header::HOST)
        .is_some_and(|h| h == c.host.as_str())
        || headers
            .get(header::ORIGIN)
            .is_some_and(|o| o != format!("http://{}", c.host).as_str())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !uri.path().starts_with("/api/") {
        let path = match uri.path() {
            "/" => "index.html",
            s => s.trim_start_matches('/'),
        };
        let Some(f) = UI.get_file(path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let mime = match path.rsplit('.').next() {
            Some("js") => "text/javascript",
            Some("ttf") => "font/ttf",
            Some("css") => "text/css",
            Some("svg") => "image/svg+xml",
            Some("html") => "text/html; charset=utf-8",
            _ => "application/octet-stream",
        };
        return ([(header::CONTENT_TYPE, mime)], f.contents()).into_response();
    }
    if !headers
        .get(header::AUTHORIZATION)
        .is_some_and(|v| v == c.authorization.as_str())
    {
        return (StatusCode::UNAUTHORIZED, tr!(open_locally)).into_response();
    }
    match (method, uri.path()) {
        (Method::GET, "/api/state") => {}
        (Method::POST, "/api/placement") => {
            // Authenticated, read-only drag preview. It cannot send input,
            // modify history or honor client-supplied peer graphs.
            #[derive(serde::Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Placement {
                id: String,
                position: crate::layout::Position,
            }
            let Ok(proposed) = serde_json::from_slice::<Placement>(&body) else {
                return (StatusCode::BAD_REQUEST, tr!(invalid_request)).into_response();
            };
            let s = c.app.snapshot();
            let proposal=crate::layout::place(&s.positions,&proposed.id,proposed.position)
                .filter(|_|s.role!="receiver" && s.pair.is_none())
                .map(|positions|serde_json::json!({"positions":positions,"links":s.connections(&positions)}));
            return Json(proposal).into_response();
        }
        (Method::POST, "/api/action") => {
            let Ok(cmd) = serde_json::from_slice::<Command>(&body) else {
                return (StatusCode::BAD_REQUEST, tr!(invalid_request)).into_response();
            };
            let app = c.app.clone();
            let quit = cmd.action == "quit";
            match tokio::task::spawn_blocking(move || {
                if quit {
                    app.stop();
                    Ok(())
                } else {
                    app.command(cmd)
                }
            })
            .await
            {
                Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                Ok(Err(e)) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
                Ok(Ok(())) => {
                    if quit {
                        c.quit.notify_one()
                    }
                }
            }
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    }
    Json(c.app.state()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_console_checks_host_origin_and_capability() {
        let dir = tempfile::tempdir().unwrap();
        let app = App::new(dir.path().join("config.json")).unwrap();
        let local = "127.0.0.1:43210";
        let c = Control {
            app,
            host: local.into(),
            authorization: "Bearer fixture".into(),
            quit: Arc::new(Notify::new()),
        };
        for (host, origin, auth, status) in [
            (local, "", "", StatusCode::UNAUTHORIZED),
            (
                local,
                "https://example.com",
                "Bearer fixture",
                StatusCode::FORBIDDEN,
            ),
            ("example.com", "", "Bearer fixture", StatusCode::FORBIDDEN),
            (
                local,
                "http://127.0.0.1:43210",
                "Bearer fixture",
                StatusCode::OK,
            ),
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, host.parse().unwrap());
            if !origin.is_empty() {
                headers.insert(header::ORIGIN, origin.parse().unwrap());
            }
            headers.insert(header::AUTHORIZATION, auth.parse().unwrap());
            let before = c.app.snapshot().positions;
            let preview = handle(
                State(c.clone()),
                headers.clone(),
                Method::POST,
                Uri::from_static("/api/placement"),
                Bytes::from_static(br#"{"id":"local","position":{"x":1200,"y":0}}"#),
            )
            .await;
            assert_eq!(preview.status(), status);
            if status == StatusCode::OK {
                let body = axum::body::to_bytes(preview.into_body(), 8192)
                    .await
                    .unwrap();
                let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(value["positions"]["local"]["x"], 1200);
                assert_eq!(value["links"], serde_json::json!([]));
                assert_eq!(before, c.app.snapshot().positions);
                assert!(!c.app.snapshot().can_undo);
            }
            let res = handle(
                State(c.clone()),
                headers,
                Method::GET,
                Uri::from_static("/api/state"),
                Bytes::new(),
            )
            .await;
            assert_eq!(res.status(), status);
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
            let body = axum::body::to_bytes(res.into_body(), 8192).await.unwrap();
            let text = std::str::from_utf8(&body).unwrap();
            assert!(!text.contains("\"key\"") && !text.contains("Bearer fixture"));
        }
    }
}

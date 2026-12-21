use std::path::PathBuf;
use tauri::http::{Method, Request, Response, StatusCode};
use tauri::UriSchemeResponder;
use wtfvault_core::armory::fetch_zam_asset;

pub fn handle_zam_request(
    cache_dir: PathBuf,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    if request.method() == Method::OPTIONS {
        let resp = Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header("Access-Control-Allow-Origin", "*")
            .header("Access-Control-Allow-Methods", "GET, OPTIONS")
            .header("Access-Control-Allow-Headers", "*")
            .body(Vec::new())
            .unwrap();
        responder.respond(resp);
        return;
    }

    let path = request.uri().path().to_string();
    tauri::async_runtime::spawn(async move {
        match fetch_zam_asset(&cache_dir, &path).await {
            Ok((bytes, mime)) => {
                let resp = Response::builder()
                    .status(StatusCode::OK)
                    .header("Content-Type", mime)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Cache-Control", "public, max-age=604800")
                    .body(bytes)
                    .unwrap_or_else(|_| {
                        Response::builder()
                            .status(StatusCode::INTERNAL_SERVER_ERROR)
                            .header("Access-Control-Allow-Origin", "*")
                            .body(Vec::new())
                            .unwrap()
                    });
                responder.respond(resp);
            }
            Err(err) => {
                let msg = err.to_string();
                let status = if msg.contains("HTTP 404") {
                    StatusCode::NOT_FOUND
                } else if msg.contains("Disallowed") {
                    StatusCode::FORBIDDEN
                } else {
                    StatusCode::BAD_GATEWAY
                };
                let resp = Response::builder()
                    .status(status)
                    .header("Content-Type", "text/plain; charset=utf-8")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(msg.into_bytes())
                    .unwrap();
                responder.respond(resp);
            }
        }
    });
}

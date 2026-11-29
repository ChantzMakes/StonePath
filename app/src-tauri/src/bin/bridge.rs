//! Dev-only HTTP bridge: `POST /api/<command>` with a JSON body runs the same
//! [`stonepath_app_lib::api`] functions the Tauri commands use. Lets the UI
//! run (and be tested) in an ordinary browser via `npm run dev`.
//! Listens on 127.0.0.1 only. Not shipped in release bundles.

use tiny_http::{Header, Response, Server};

const ADDR: &str = "127.0.0.1:5174";

/// Where the bridge keeps the tool library (the desktop app uses its config
/// folder): `STONEPATH_DEV_LIBRARY`, or `target/dev-tool-library.json`.
fn library_path() -> std::path::PathBuf {
    std::env::var_os("STONEPATH_DEV_LIBRARY")
        .map(Into::into)
        .unwrap_or_else(|| "target/dev-tool-library.json".into())
}

/// Commands that touch files, handled here rather than in `api::dispatch`.
fn local(cmd: &str, args: &serde_json::Value) -> Option<Result<serde_json::Value, String>> {
    use stonepath_app_lib::api;
    let path = library_path();
    Some(match cmd {
        "load_library" => {
            let text = std::fs::read_to_string(&path).ok();
            api::parse_library(text.as_deref()).map(|library| {
                serde_json::json!({ "path": path.display().to_string(), "library": library })
            })
        }
        "save_library" => serde_json::from_value(args["library"].clone())
            .map_err(|e| format!("bad arguments: {e}"))
            .and_then(|l| api::library_json(&l))
            .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()))
            .map(|_| serde_json::Value::Null),
        _ => return None,
    })
}

fn main() {
    let server = Server::http(ADDR).expect("bind dev bridge");
    eprintln!("stonepath dev bridge on http://{ADDR}");
    let json = Header::from_bytes("Content-Type", "application/json").unwrap();
    for mut req in server.incoming_requests() {
        let url = req.url().to_string();
        let Some(cmd) = url.strip_prefix("/api/") else {
            let _ = req.respond(Response::from_string("not found").with_status_code(404));
            continue;
        };
        let cmd = cmd.to_string();
        let mut body = String::new();
        let result = req
            .as_reader()
            .read_to_string(&mut body)
            .map_err(|e| e.to_string())
            .and_then(|_| {
                serde_json::from_str::<serde_json::Value>(&body).map_err(|e| e.to_string())
            });
        if let Ok(args) = &result
            && let Some(bytes) = stonepath_app_lib::api::dispatch_binary(&cmd, args)
        {
            let octet = Header::from_bytes("Content-Type", "application/octet-stream").unwrap();
            let _ = match bytes {
                Ok(b) => req.respond(Response::from_data(b).with_header(octet)),
                Err(e) => req.respond(
                    Response::from_string(serde_json::json!({ "error": e }).to_string())
                        .with_status_code(400)
                        .with_header(json.clone()),
                ),
            };
            continue;
        }
        let result = result.and_then(|args| {
            local(&cmd, &args).unwrap_or_else(|| stonepath_app_lib::api::dispatch(&cmd, args))
        });
        let (status, payload) = match result {
            Ok(v) => (200, v),
            Err(e) => (400, serde_json::json!({ "error": e })),
        };
        let _ = req.respond(
            Response::from_string(payload.to_string())
                .with_status_code(status)
                .with_header(json.clone()),
        );
    }
}

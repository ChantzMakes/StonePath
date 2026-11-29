//! Dev-only HTTP bridge: `POST /api/<command>` with a JSON body runs the same
//! [`stonepath_app_lib::api`] functions the Tauri commands use. Lets the UI
//! run (and be tested) in an ordinary browser via `npm run dev`.
//! Listens on 127.0.0.1 only. Not shipped in release bundles.

use tiny_http::{Header, Response, Server};

const ADDR: &str = "127.0.0.1:5174";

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
            .and_then(|_| serde_json::from_str(&body).map_err(|e| e.to_string()))
            .and_then(|args| stonepath_app_lib::api::dispatch(&cmd, args));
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

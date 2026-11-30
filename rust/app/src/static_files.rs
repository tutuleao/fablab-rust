use axum::body::Body;
use axum::http::StatusCode;
use axum::response::Response;
use std::path::{Component, Path, PathBuf};

use crate::api::Ctx;

fn page_route(path: &str) -> Option<&'static str> {
    match path {
        "/" | "/admin" | "/admin.html" => Some("index.html"),
        "/app" | "/app.html" => Some("app.html"),
        "/projetos" | "/projetos.html" => Some("projetos.html"),
        "/admin/dashboard" | "/admin-dashboard.html" => Some("admin-dashboard.html"),
        _ => None,
    }
}

fn mime_type(extension: &str) -> &'static str {
    match extension {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn resolve(base: &Path, relative: &str) -> PathBuf {
    let mut out = base.to_path_buf();
    for component in Path::new(relative).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(part) => out.push(part),
            Component::RootDir | Component::Prefix(_) => {
                out = PathBuf::from(component.as_os_str());
            }
        }
    }
    out
}

fn public_dir() -> PathBuf {
    match std::env::var("PUBLIC_DIR") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public"),
    }
}

pub fn serve(ctx: &Ctx) -> Response {
    if ctx.method != "GET" && ctx.method != "HEAD" {
        return crate::api::json_error(405, "Método não permitido.");
    }
    let relative = page_route(&ctx.path).unwrap_or_else(|| ctx.path.trim_start_matches('/'));
    let public = public_dir();
    let file = resolve(&public, relative);
    if !file.starts_with(&public) {
        return html_error(404, "Página não encontrada.");
    }
    let Ok(metadata) = std::fs::metadata(&file) else {
        return html_error(404, "Página não encontrada.");
    };
    if !metadata.is_file() {
        return html_error(404, "Página não encontrada.");
    }
    let Ok(bytes) = std::fs::read(&file) else {
        return html_error(404, "Página não encontrada.");
    };
    let extension = file
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    let body_len = bytes.len();
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", mime_type(&extension))
        .header("content-length", body_len.to_string())
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .header("x-frame-options", "DENY")
        .header("referrer-policy", "same-origin")
        .body(Body::from(bytes))
        .expect("static response")
}

fn html_error(status: u16, message: &str) -> Response {
    let body = format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{status} — Rede Fab Lab</title>
<style>
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#f6f6f6;font-family:'Segoe UI',Arial,sans-serif;color:#171717}}
.box{{background:#fff;border:1px solid #e7e7e7;border-top:5px solid #e30613;border-radius:18px;padding:40px;max-width:420px;text-align:center;box-shadow:0 20px 50px rgba(0,0,0,.07)}}
strong{{display:block;font-size:64px;line-height:1;color:#e30613;letter-spacing:-.06em}}
h1{{font-size:22px;margin:14px 0 8px}}p{{color:#777;font-size:14px;margin:0 0 22px}}
a{{display:inline-block;background:#e30613;color:#fff;text-decoration:none;font-weight:700;font-size:13px;padding:12px 18px;border-radius:10px}}
</style></head><body><div class="box"><strong>{status}</strong><h1>{message}</h1><p>Verifique o endereço ou volte para a página inicial.</p><a href="/">Ir para o login</a></div></body></html>"#
    );
    let length = body.len();
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::NOT_FOUND))
        .header("content-type", "text/html; charset=utf-8")
        .header("content-length", length.to_string())
        .header("cache-control", "no-store")
        .body(Body::from(body))
        .expect("html response")
}

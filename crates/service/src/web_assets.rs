use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, Method, header},
    response::{IntoResponse, Response},
};

use crate::{Fault, auth::random_hex};

include!(concat!(env!("OUT_DIR"), "/frontend_assets.rs"));
const INDEX: &str = include_str!("../../../apps/frontend/dist/index.html");

fn navigation(path: &str, headers: &HeaderMap) -> bool {
    path == "/"
        || !path.starts_with("//")
            && !path
                .split('/')
                .nth(1)
                .is_some_and(|part| part.eq_ignore_ascii_case("assets"))
            && path
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"/-_".contains(&byte))
            && headers.get_all(header::ACCEPT).iter().any(|value| {
                value.to_str().is_ok_and(|value| {
                    value.split(',').any(|format| {
                        format
                            .split(';')
                            .next()
                            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("text/html"))
                    })
                })
            })
}

pub(crate) fn serve(
    method: &Method,
    path: &str,
    headers: &HeaderMap,
    origin: &str,
) -> Result<Response, Fault> {
    let missing = || Fault::new(404, "not_found", "Unknown page or static asset.");
    if !matches!(*method, Method::GET | Method::HEAD) || path.len() > 2048 {
        return Err(missing());
    }
    let head = *method == Method::HEAD;
    if let Some((_, mime, hashed, bytes)) = path.strip_prefix('/').and_then(|name| {
        ASSETS
            .binary_search_by_key(&name, |asset| asset.0)
            .ok()
            .map(|index| ASSETS[index])
    }) {
        let cache = if hashed {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return Ok((
            [
                (header::CONTENT_TYPE, HeaderValue::from_static(mime)),
                (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
                (header::CONTENT_LENGTH, HeaderValue::from(bytes.len())),
            ],
            if head {
                Body::empty()
            } else {
                Body::from(bytes)
            },
        )
            .into_response());
    }
    if path != "/index.html" && !navigation(path, headers) {
        return Err(missing());
    }
    let nonce = random_hex::<24>()?;
    let document = INDEX.replace("__TAURI_STYLE_NONCE__", &nonce);
    let socket = if let Some(authority) = origin.strip_prefix("https://") {
        format!("wss://{authority}")
    } else {
        format!(
            "ws://{}",
            origin.strip_prefix("http://").ok_or_else(Fault::internal)?
        )
    };
    let csp = HeaderValue::from_str(&format!("default-src 'none'; script-src 'self'; style-src 'self' 'nonce-{nonce}'; style-src-attr 'unsafe-inline'; img-src 'self'; font-src 'self'; connect-src 'self' {socket}; frame-ancestors 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"))
        .map_err(|_| Fault::internal())?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            ),
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::CONTENT_LENGTH, HeaderValue::from(document.len())),
        ],
        if head {
            Body::empty()
        } else {
            Body::from(document)
        },
    )
        .into_response())
}

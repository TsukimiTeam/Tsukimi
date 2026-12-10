use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    body::to_bytes,
    extract::{
        Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket, rejection::WebSocketUpgradeRejection},
    },
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::any,
};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tsukimi_local::{LocalOwner, LocalRequest, LocalResponse};

#[path = "web_assets.rs"]
mod assets;

use crate::{
    Fault, Service,
    auth::{Auth, Issued, Session, TTL},
    remote, request_id,
    tls::Endpoint,
};

#[derive(Clone)]
pub(super) enum Live {
    Mutation,
}

#[derive(Clone)]
struct Web {
    service: Service,
    auth: Arc<Auth>,
    host: Arc<str>,
    origin: Arc<str>,
    cookie: Arc<str>,
    started: Instant,
    streams: Arc<Semaphore>,
}

pub(super) async fn router(
    owner: Arc<LocalOwner>,
    service: Service,
    endpoint: &Endpoint,
) -> anyhow::Result<(Router, Option<crate::setup_console::SetupCode>)> {
    let cookie: Arc<str> = service
        .remote
        .as_ref()
        .map(|remote| format!("__Host-tsukimi_{}", remote.host_id))
        .unwrap_or_else(|| "tsukimi_session".into())
        .into();
    let (auth, setup_code) = Auth::open(owner, service.remote.clone()).await?;
    let state = Web {
        auth: Arc::new(auth),
        service,
        host: endpoint.authority.as_str().into(),
        origin: endpoint.origin.as_str().into(),
        cookie,
        started: Instant::now(),
        streams: Arc::new(Semaphore::new(32)),
    };
    Ok((
        Router::new()
            .route("/api/v1/events/ws", any(ws_entry))
            .route("/api/v1/remote/events/ws", any(ws_entry))
            .fallback(http_entry)
            .layer(middleware::from_fn_with_state(state.clone(), boundary))
            .with_state(state),
        setup_code,
    ))
}

fn json_response(reply: LocalResponse) -> Response {
    (
        StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(reply.body),
    )
        .into_response()
}

fn field<'a>(headers: &'a HeaderMap, name: &str) -> Result<Option<&'a str>, Fault> {
    let mut iter = headers.get_all(name).iter();
    let value = iter
        .next()
        .map(|v| v.to_str())
        .transpose()
        .map_err(|_| Fault::new(400, "invalid_header", "Invalid request header."))?;
    if iter.next().is_some() {
        return Err(Fault::new(
            400,
            "invalid_header",
            "Repeated request header.",
        ));
    }
    Ok(value)
}

fn origin_policy(state: &Web, req: &Request) -> Result<(), Fault> {
    if field(req.headers(), "host")? != Some(&*state.host)
        || req.uri().authority().is_some()
        || req
            .headers()
            .keys()
            .any(|name| name.as_str() == "forwarded" || name.as_str().starts_with("x-forwarded-"))
    {
        return Err(Fault::new(
            403,
            "host_denied",
            "Unrecognized authority or forwarding metadata.",
        ));
    }
    let origin = field(req.headers(), "origin")?;
    let required = !matches!(req.method().as_str(), "GET" | "HEAD")
        || req.uri().path().ends_with("/events/ws");
    if (required || origin.is_some()) && origin != Some(&*state.origin) {
        return Err(Fault::new(
            403,
            "origin_denied",
            "A matching Origin is required.",
        ));
    }
    if field(req.headers(), "x-tsukimi-protocol")?.is_some_and(|v| v != "1") {
        return Err(Fault::new(
            426,
            "incompatible_protocol",
            "Only protocol major 1 is supported.",
        ));
    }
    Ok(())
}

async fn boundary(State(state): State<Web>, mut req: Request, next: Next) -> Response {
    let id = request_id();
    let mut result = match origin_policy(&state, &req) {
        Ok(()) => {
            req.extensions_mut().insert(id.clone());
            next.run(req).await
        }
        Err(error) => json_response(error.response(&id)),
    };
    let headers = result.headers_mut();
    headers.insert(
        "x-request-id",
        HeaderValue::from_str(&id).expect("generated ASCII identifier"),
    );
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    if let Some(remote) = &state.service.remote {
        headers.insert(
            "x-tsukimi-host-id",
            HeaderValue::from_str(&remote.host_id).expect("validated identity"),
        );
    }
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ));
    result
}

fn cookie<'a>(state: &Web, headers: &'a HeaderMap) -> Result<&'a str, Fault> {
    let cookie = field(headers, "cookie")?.unwrap_or("");
    let mut values = cookie
        .split(';')
        .map(str::trim)
        .filter_map(|part| part.split_once('='))
        .filter_map(|(name, value)| (name == &*state.cookie).then_some(value));
    let value = values.next().unwrap_or("");
    if value.len() != 64
        || !value.bytes().all(|byte| byte.is_ascii_hexdigit())
        || values.next().is_some()
    {
        return Err(Fault::new(
            401,
            "unauthenticated",
            "A valid web session is required.",
        ));
    }
    Ok(value)
}

fn session_cookie(state: &Web, value: &str, age: u64) -> HeaderValue {
    let policy = if state.service.remote.is_some() {
        "Secure; Path=/"
    } else {
        "Path=/api/v1"
    };
    HeaderValue::from_str(&format!(
        "{}={value}; HttpOnly; SameSite=Strict; {policy}; Max-Age={age}",
        state.cookie
    ))
    .expect("validated session cookie")
}

fn credentials(state: &Web, issued: Issued) -> Response {
    let mut response = Json(issued.session.view()).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        session_cookie(state, &issued.token, TTL),
    );
    response
}

async fn http_entry(State(state): State<Web>, req: Request) -> Response {
    let id = req
        .extensions()
        .get::<String>()
        .cloned()
        .unwrap_or_else(request_id);
    match http(&state, req, &id).await {
        Ok(reply) => reply,
        Err(error) => json_response(error.response(&id)),
    }
}

async fn http(state: &Web, req: Request, id: &str) -> Result<Response, Fault> {
    let (parts, payload) = req.into_parts();
    let path = parts.uri.path();
    let method = parts.method.as_str();
    if !path
        .split('/')
        .nth(1)
        .is_some_and(|part| part.eq_ignore_ascii_case("api"))
    {
        return assets::serve(&parts.method, path, &parts.headers, &state.origin);
    }
    let target = parts
        .uri
        .path_and_query()
        .map(|uri| uri.as_str())
        .unwrap_or("");
    if !path.starts_with("/api/v1/") || target.len() > 2048 {
        return Err(Fault::new(404, "not_found", "Unknown API path."));
    }
    let write = method != "GET";
    let auth_path = path.starts_with("/api/v1/auth/");
    let resume = path == "/api/v1/auth/session";
    if auth_path && (method != if resume { "GET" } else { "POST" } || parts.uri.query().is_some()) {
        return Err(Fault::new(
            400,
            "invalid_request",
            "Unexpected authentication method or query string.",
        ));
    }
    if resume
        && (field(&parts.headers, "x-tsukimi-protocol")? != Some("1")
            || field(&parts.headers, "sec-fetch-site")?.is_some_and(|site| site != "same-origin"))
    {
        return Err(Fault::new(
            403,
            "origin_denied",
            "Session recovery requires a same-origin protocol request.",
        ));
    }
    let public = auth_path && matches!(path, "/api/v1/auth/setup" | "/api/v1/auth/login");
    let remote = state.service.remote.as_deref();
    let _access = match remote {
        Some(remote) => Some(remote.access.read().await),
        None => None,
    };
    let session = if public {
        None
    } else {
        Some(
            state
                .auth
                .authorize(
                    cookie(state, &parts.headers)?,
                    field(&parts.headers, "x-csrf-token")?,
                    write,
                )
                .await?,
        )
    };
    if resume {
        return Ok(Json(session.as_ref().ok_or_else(Fault::internal)?.view()).into_response());
    }
    let body = if write {
        if field(&parts.headers, "content-type")?
            .and_then(|value| value.split(';').next())
            .map(str::trim)
            != Some("application/json")
        {
            return Err(Fault::new(
                415,
                "invalid_content_type",
                "A JSON request body is required.",
            ));
        }
        let bytes = tokio::time::timeout(Duration::from_secs(5), to_bytes(payload, 32 * 1024))
            .await
            .map_err(|_| Fault::new(408, "body_timeout", "Request body timed out."))?
            .map_err(|_| Fault::new(413, "body_limit", "Request body exceeds the limit."))?;
        Some(
            serde_json::from_slice::<Value>(&bytes)
                .map_err(|_| Fault::new(400, "invalid_json", "Malformed JSON body."))?,
        )
    } else {
        None
    };
    if auth_path {
        let input = body.unwrap_or(Value::Null);
        let invalid = |_| Fault::new(422, "invalid_request", "Unexpected authentication fields.");
        return match path {
            "/api/v1/auth/setup" | "/api/v1/auth/login" => {
                let setup = path.ends_with("/setup");
                let issued = if setup {
                    state
                        .auth
                        .setup(serde_json::from_value(input).map_err(invalid)?)
                        .await
                } else {
                    state
                        .auth
                        .login(
                            serde_json::from_value(input).map_err(invalid)?,
                            cookie(state, &parts.headers).ok(),
                        )
                        .await
                };
                if let Some(remote) = remote {
                    let subject = issued
                        .as_ref()
                        .map(|item| item.session.subject())
                        .unwrap_or("unknown");
                    if !matches!(&issued, Err(error) if error.0 == 429)
                        && let Err(error) = remote
                            .audit(
                                subject,
                                None,
                                if setup { "auth.setup" } else { "auth.login" },
                                if issued.is_ok() { "accepted" } else { "denied" },
                                id,
                            )
                            .await
                    {
                        if let Ok(issued) = issued {
                            state.auth.revoke(&issued.token).await;
                        }
                        return Err(error);
                    }
                }
                Ok(credentials(state, issued?))
            }
            "/api/v1/auth/logout" if input == json!({}) => {
                state.auth.revoke(cookie(state, &parts.headers)?).await;
                if let Some(remote) = remote {
                    remote
                        .audit(
                            session.as_ref().ok_or_else(Fault::internal)?.subject(),
                            None,
                            "auth.logout",
                            "accepted",
                            id,
                        )
                        .await?;
                }
                let mut response = Json(json!({"ok":true})).into_response();
                response
                    .headers_mut()
                    .insert(header::SET_COOKIE, session_cookie(state, "", 0));
                Ok(response)
            }
            _ => Err(Fault::new(
                400,
                "invalid_request",
                "Unknown authentication operation or fields.",
            )),
        };
    }
    let session = session.ok_or_else(Fault::internal)?;
    if let Some(remote) = remote {
        if method == "GET" && path == "/api/v1/remote/host" && parts.uri.query().is_none() {
            return Ok(Json(remote.host(&session)).into_response());
        }
        if !path.starts_with("/api/v1/remote/") {
            return Err(remote::forbidden());
        }
        require_host(remote, field(&parts.headers, "x-tsukimi-host-id")?)?;
        let query = parts.uri.query().unwrap_or("");
        let result = match (method, path) {
            ("GET", "/api/v1/remote/snapshot" | "/api/v1/remote/instances") if query.is_empty() => {
                remote.snapshot(&session).await?
            }
            ("GET", "/api/v1/remote/events") => remote.events(&session, query).await?,
            ("POST", path) if query.is_empty() => {
                let segments = path.split('/').collect::<Vec<_>>();
                let [
                    "",
                    "api",
                    "v1",
                    "remote",
                    "instances",
                    instance,
                    "files",
                    "list",
                ] = segments.as_slice()
                else {
                    return Err(remote::forbidden());
                };
                if !field(&parts.headers, "idempotency-key")?.is_some_and(|key| {
                    !key.is_empty()
                        && key.len() <= 128
                        && key.bytes().all(|byte| byte.is_ascii_graphic())
                }) {
                    return Err(Fault::new(
                        400,
                        "VALIDATION_ERROR",
                        "Supply a bounded idempotency key.",
                    ));
                }
                remote
                    .file_list(
                        &state.service.engine,
                        &session,
                        instance,
                        body.ok_or_else(Fault::internal)?,
                        id,
                    )
                    .await?
            }
            _ => return Err(remote::forbidden()),
        };
        return Ok(Json(result).into_response());
    }
    let reply = state
        .service
        .call(
            LocalRequest {
                method: method.into(),
                path: target.into(),
                body,
                idempotency_key: field(&parts.headers, "idempotency-key")?.map(str::to_owned),
            },
            session.role,
            id,
        )
        .await;
    Ok(json_response(reply))
}

fn require_host(remote: &remote::Remote, supplied: Option<&str>) -> Result<(), Fault> {
    if supplied == Some(&remote.host_id) {
        return Ok(());
    }
    Err(Fault::new(
        409,
        "REMOTE_HOST_MISMATCH",
        "Bind this request to the negotiated host identity.",
    ))
}

fn after(uri: &Uri) -> Result<u64, Fault> {
    match uri.query() {
        None => Ok(0),
        Some(query) => query
            .strip_prefix("after=")
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(|| {
                Fault::new(
                    400,
                    "invalid_cursor",
                    "Expected a nonnegative event cursor.",
                )
            }),
    }
}

async fn ws_entry(
    State(state): State<Web>,
    axum::Extension(id): axum::Extension<String>,
    uri: Uri,
    headers: HeaderMap,
    upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    let open = async {
        let remote = state.service.remote.as_deref();
        let access = match remote {
            Some(remote) => Some(remote.access.read().await),
            None => None,
        };
        let token = cookie(&state, &headers)?.to_owned();
        let session = state.auth.authorize(&token, None, false).await?;
        let cursor = match remote {
            Some(remote) if uri.path() == "/api/v1/remote/events/ws" => {
                let expected = format!("hostId={}&after=", remote.host_id);
                let raw = uri
                    .query()
                    .and_then(|query| query.strip_prefix(&expected))
                    .ok_or_else(|| {
                        Fault::new(
                            409,
                            "REMOTE_HOST_MISMATCH",
                            "Bind the subscription to the negotiated host identity.",
                        )
                    })?;
                remote_cursor(raw)?
            }
            None if uri.path() == "/api/v1/events/ws" => after(&uri)?,
            _ => return Err(remote::forbidden()),
        };
        event_page(&state, &session, cursor, 1).await?;
        let permit = state
            .streams
            .clone()
            .try_acquire_owned()
            .map_err(|_| Fault::new(429, "stream_limit", "Stream capacity reached."))?;
        let upgrade = upgrade
            .map_err(|_| Fault::new(400, "invalid_upgrade", "Expected a WebSocket upgrade."))?;
        drop(access);
        Ok::<_, Fault>(
            upgrade
                .max_message_size(4096)
                .max_frame_size(4096)
                .on_upgrade(move |socket| async move {
                    let _permit = permit;
                    stream(socket, state, token, cursor).await;
                }),
        )
    }
    .await;
    open.unwrap_or_else(|error| json_response(error.response(&id)))
}

fn remote_cursor(raw: &str) -> Result<u64, Fault> {
    raw.parse::<u64>()
        .ok()
        .filter(|cursor| {
            *cursor <= 9_007_199_254_740_991 && raw.bytes().all(|byte| byte.is_ascii_digit())
        })
        .ok_or_else(|| {
            Fault::new(
                400,
                "invalid_cursor",
                "Expected a nonnegative event cursor.",
            )
        })
}

async fn event_page(
    state: &Web,
    session: &Session,
    cursor: u64,
    limit: usize,
) -> Result<Value, Fault> {
    let query = format!("after={cursor}&limit={limit}");
    if let Some(remote) = &state.service.remote {
        return remote.events(session, &query).await;
    }
    state
        .service
        .engine
        .call(
            "GET",
            "/api/v1/events",
            &query,
            Value::Null,
            session.role,
            None,
        )
        .await
        .map_err(|error| Fault(error.status, error.code, error.message))
}

async fn send(socket: &mut WebSocket, value: Value) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            socket.send(Message::Text(value.to_string().into()))
        )
        .await,
        Ok(Ok(()))
    )
}

async fn stream(mut socket: WebSocket, state: Web, token: String, mut cursor: u64) {
    let mut live = state.service.live.subscribe();
    let mut poll = tokio::time::interval(Duration::from_millis(250));
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut metric = tokio::time::interval(Duration::from_secs(5));
    let remote = state.service.remote.as_deref();
    metric.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        let reason = tokio::select! {
            _=poll.tick()=>0,
            _=metric.tick()=>1,
            result=live.recv()=>if result.is_ok(){2}else{3},
            message=socket.recv()=>match message {Some(Ok(Message::Ping(_) | Message::Pong(_)))=>continue,_=>break},
        };
        let access = match remote {
            Some(remote) => Some(remote.access.read().await),
            None => None,
        };
        let Ok(session) = state.auth.authorize(&token, None, false).await else {
            break;
        };
        if reason == 3 {
            let _ = send(
                &mut socket,
                json!({"kind":"resync","reason":"buffer_overflow"}),
            )
            .await;
            break;
        }
        if reason == 1 {
            if remote.is_none() && session.role=="admin" && !send(&mut socket,json!({"kind":"telemetry","uptimeMs":state.started.elapsed().as_millis() as u64,"activeSessions":state.auth.active().await})).await{break}
            continue;
        }
        if remote.is_none() && reason==2 && session.role=="admin" && !send(&mut socket,json!({"kind":"log","level":"info","message":"Authorized mutation committed or replayed."})).await{break}
        let page = event_page(&state, &session, cursor, 100).await;
        drop(access);
        let Ok(page) = page else {
            let _ = send(
                &mut socket,
                json!({"kind":"resync","reason":"cursor_invalid"}),
            )
            .await;
            break;
        };
        if page["hasMore"] == true {
            let _ = send(
                &mut socket,
                json!({"kind":"resync","reason":"replay_window_exceeded"}),
            )
            .await;
            break;
        }
        if let Some(items) = page["items"].as_array() {
            for event in items {
                let _access = match remote {
                    Some(remote) => Some(remote.access.read().await),
                    None => None,
                };
                if state.auth.authorize(&token, None, false).await.is_err()
                    || !send(&mut socket, json!({"kind":"event","event":event})).await
                {
                    return;
                }
            }
        }
        if let Some(next) = page["cursor"].as_u64() {
            cursor = next
        } else {
            break;
        }
    }
    let _ = tokio::time::timeout(
        Duration::from_millis(500),
        socket.send(Message::Close(None)),
    )
    .await;
}

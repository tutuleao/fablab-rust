use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use axum::routing::any;
use serde_json::{Map, Value, json};

use crate::dates;
use crate::session;
use crate::store::{self, Backend};

const ROOMS: [&str; 27] = [
    "6A", "6B", "6C", "7A", "7B", "7C", "8A", "8B", "8C", "9A", "9B", "9C", "1A", "1B", "1C", "2A",
    "2B", "2C", "3A", "3B", "3C", "4A", "4B", "4C", "5A", "5B", "5C",
];

const AVG_TIMES: [&str; 6] = [
    "50 min",
    "1h40min",
    "2h30min",
    "3h20min",
    "4h10min",
    "Mais de 4h",
];

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Mutex<Backend>>,
    pub http: reqwest::Client,
}

pub fn router(state: AppState) -> Router {
    Router::new().fallback(any(entry)).with_state(state)
}

pub struct Ctx {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Ctx {
    fn query(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    fn header(&self, key: &str) -> Option<&str> {
        self.headers.get(key).and_then(|value| value.to_str().ok())
    }

    fn json_body(&self) -> Result<Value, Response> {
        let raw = String::from_utf8_lossy(&self.body);
        if raw.trim().is_empty() {
            return Ok(json!({}));
        }
        serde_json::from_str(&raw).map_err(|_| json_response(400, json!({ "error": "JSON inválido." })))
    }

    fn origin(&self) -> String {
        match self.header("host") {
            Some(host) if !host.is_empty() => format!("http://{host}"),
            _ => "http://localhost".to_string(),
        }
    }
}

async fn entry(State(state): State<AppState>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let raw_path = parts.uri.path().to_string();
    let path = match percent_encoding::percent_decode_str(&raw_path).decode_utf8() {
        Ok(decoded) => decoded.into_owned(),
        Err(_) => return json_response(400, json!({ "error": "Endereço inválido." })),
    };
    let query = parse_query(parts.uri.query().unwrap_or(""));
    let bytes = match to_bytes(body, 6_000_000).await {
        Ok(bytes) => bytes.to_vec(),
        Err(_) => {
            return json_response(413, json!({ "error": "Conteúdo enviado muito grande." }));
        }
    };
    let ctx = Ctx {
        method: parts.method.as_str().to_string(),
        path,
        query,
        headers: parts.headers,
        body: bytes,
    };

    let mut response = if ctx.path == "/api/upload/image" && ctx.method == "POST" {
        handle_upload(&state, &ctx).await
    } else if ctx.path == "/api/health" {
        handle_health(&state, &ctx)
    } else if ctx.path.starts_with("/api/") {
        let mut store = state.store.lock().expect("store lock");
        let response = handle_api(&mut store, &ctx);
        match store.take_error() {
            Some(error) => store_error_response(&error),
            None => response,
        }
    } else {
        crate::static_files::serve(&ctx)
    };

    if ctx.method == "HEAD" {
        *response.body_mut() = Body::empty();
    }
    response
}

fn parse_query(raw: &str) -> Vec<(String, String)> {
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_component(key), decode_component(value))
        })
        .collect()
}

fn decode_component(value: &str) -> String {
    percent_encoding::percent_decode_str(&value.replace('+', " "))
        .decode_utf8_lossy()
        .into_owned()
}

fn json_response(status: u16, payload: Value) -> Response {
    let body = serde_json::to_vec(&payload).unwrap_or_default();
    let mut response = Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header("content-type", "application/json; charset=utf-8")
        .header("content-length", body.len().to_string())
        .header("cache-control", "no-store")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(body))
        .expect("json response");
    response.headers_mut().remove(header::TRANSFER_ENCODING);
    response
}

pub fn json_error(status: u16, message: &str) -> Response {
    json_response(status, json!({ "error": message }))
}

fn json_cookie(status: u16, payload: Value, cookie: String) -> Response {
    let mut response = json_response(status, payload);
    if let Ok(value) = cookie.parse() {
        response.headers_mut().insert("set-cookie", value);
    }
    response
}

fn text_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(other) => other.to_string(),
    }
}

fn clean_text(value: Option<&Value>, max_length: usize) -> String {
    let raw = text_value(value);
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_length).collect()
}

fn js_number(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Null) => 0.0,
        Some(Value::Bool(true)) => 1.0,
        Some(Value::Bool(false)) => 0.0,
        Some(Value::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

fn is_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0
}

fn is_valid_room(room: &str) -> bool {
    ROOMS.contains(&room.to_uppercase().as_str())
}

fn get_session(store: &mut Backend, ctx: &Ctx) -> Option<Value> {
    let token = session::read_session_token(ctx.header("cookie"))?;
    let payload = session::verify(&token)?;
    let uid = payload.get("uid")?.as_str()?;
    let user = store.find_user_by_id(uid)?;
    if payload.get("pv").and_then(Value::as_str) != Some(session::password_version(&user).as_str()) {
        return None;
    }
    Some(user)
}

fn require_auth(store: &mut Backend, ctx: &Ctx) -> Result<Value, Response> {
    get_session(store, ctx).ok_or_else(|| {
        json_response(
            401,
            json!({ "error": "Sessão expirada. Faça login novamente." }),
        )
    })
}

fn require_admin(store: &mut Backend, ctx: &Ctx) -> Result<Value, Response> {
    let user = require_auth(store, ctx)?;
    if user.get("role").and_then(Value::as_str) != Some("admin") {
        return Err(json_response(
            403,
            json!({ "error": "Acesso restrito ao administrador." }),
        ));
    }
    Ok(user)
}

fn is_staff(user: &Value) -> bool {
    matches!(
        user.get("role").and_then(Value::as_str),
        Some("admin") | Some("user")
    )
}

fn require_staff(store: &mut Backend, ctx: &Ctx) -> Result<Value, Response> {
    let user = require_auth(store, ctx)?;
    if !is_staff(&user) {
        return Err(json_response(
            403,
            json!({ "error": "Esta área é exclusiva de professores e administradores." }),
        ));
    }
    Ok(user)
}

fn require_device(ctx: &Ctx) -> Result<(), Response> {
    let expected = std::env::var("DEVICE_TOKEN").unwrap_or_default();
    if expected.is_empty() {
        return Err(json_response(
            503,
            json!({ "error": "Dispositivo não configurado. Defina DEVICE_TOKEN na Vercel." }),
        ));
    }
    if ctx.header("x-device-token").unwrap_or("") != expected {
        return Err(json_response(
            401,
            json!({ "error": "Token do dispositivo inválido." }),
        ));
    }
    Ok(())
}

fn users_by_id(store: &mut Backend) -> HashMap<String, Value> {
    let mut map = HashMap::new();
    for user in store.list_users() {
        if let Some(id) = user.get("id").and_then(Value::as_str) {
            map.insert(id.to_string(), user);
        }
    }
    map
}

fn post_view(post: &Value, users: &HashMap<String, Value>, viewer: &Value) -> Value {
    let author = post
        .get("authorId")
        .and_then(Value::as_str)
        .and_then(|id| users.get(id));
    let coauthor = post
        .get("coauthorId")
        .and_then(Value::as_str)
        .and_then(|id| users.get(id));

    let post_images: Vec<Value> = post
        .get("images")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let image_url = post
        .get("imageUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let images = if !post_images.is_empty() {
        post_images
    } else if !image_url.is_empty() {
        vec![json!(image_url)]
    } else {
        Vec::new()
    };

    let likes = post.get("likes").and_then(Value::as_array).cloned().unwrap_or_default();
    let shares = post.get("shares").and_then(Value::as_array).cloned().unwrap_or_default();
    let comments = post
        .get("comments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let viewer_id = viewer.get("id").and_then(Value::as_str).unwrap_or("");
    let author_id = post.get("authorId").and_then(Value::as_str).unwrap_or("");
    let coauthor_id = post.get("coauthorId").and_then(Value::as_str).unwrap_or("");

    let comment_views: Vec<Value> = comments
        .iter()
        .map(|comment| {
            let comment_author = comment
                .get("userId")
                .and_then(Value::as_str)
                .and_then(|id| users.get(id));
            json!({
                "id": comment.get("id"),
                "body": comment.get("body"),
                "createdAt": comment.get("createdAt"),
                "author": store::user_profile(comment_author)
            })
        })
        .collect();

    json!({
        "id": post.get("id"),
        "title": post.get("title"),
        "body": post.get("body"),
        "imageUrl": images.first().cloned().unwrap_or(json!("")),
        "images": images,
        "status": post.get("status"),
        "createdAt": post.get("createdAt"),
        "author": store::user_profile(author),
        "coauthor": store::user_profile(coauthor),
        "likeCount": likes.len(),
        "likedByMe": likes.iter().any(|value| value.as_str() == Some(viewer_id)),
        "shareCount": shares.len(),
        "commentCount": comments.len(),
        "comments": comment_views,
        "mine": author_id == viewer_id || coauthor_id == viewer_id,
        "canDelete": author_id == viewer_id || viewer.get("role").and_then(Value::as_str) == Some("admin"),
        "canSetCoauthor": author_id == viewer_id && is_staff(viewer)
    })
}

fn sort_visit_requests(mut requests: Vec<Value>) -> Vec<Value> {
    requests.sort_by(|a, b| {
        a.get("createdAt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("createdAt").and_then(Value::as_str).unwrap_or(""))
            .reverse()
    });
    requests
}

fn sort_bookings(mut bookings: Vec<Value>) -> Vec<Value> {
    bookings.sort_by(|a, b| {
        let key_a = format!(
            "{} {}",
            a.get("date").and_then(Value::as_str).unwrap_or(""),
            a.get("start").and_then(Value::as_str).unwrap_or("")
        );
        let key_b = format!(
            "{} {}",
            b.get("date").and_then(Value::as_str).unwrap_or(""),
            b.get("start").and_then(Value::as_str).unwrap_or("")
        );
        key_a.cmp(&key_b)
    });
    bookings
}

fn sort_visits(mut visits: Vec<Value>) -> Vec<Value> {
    visits.sort_by(|a, b| {
        a.get("createdAt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("createdAt").and_then(Value::as_str).unwrap_or(""))
            .reverse()
    });
    visits
}

fn overlaps(start_a: &str, end_a: &str, start_b: &str, end_b: &str) -> bool {
    dates::to_minutes(start_a) < dates::to_minutes(end_b)
        && dates::to_minutes(start_b) < dates::to_minutes(end_a)
}

fn handle_health(state: &AppState, ctx: &Ctx) -> Response {
    if ctx.method != "GET" {
        return json_response(405, json!({ "error": "Método não permitido." }));
    }
    let checks = json!({
        "supabaseUrl": std::env::var("SUPABASE_URL").is_ok(),
        "serviceRoleKey": std::env::var("SUPABASE_SERVICE_ROLE_KEY").is_ok(),
        "sessionSecret": std::env::var("SESSION_SECRET").is_ok()
    });
    let mut checks = checks;
    if ctx.query("deep") == Some("1") {
        let mut store = state.store.lock().expect("store lock");
        let requests = store.list_all_visit_requests();
        match store.take_error() {
            Some(error) => {
                checks["visitRequests"] = json!(
                    crate::supabase::hint(&error).unwrap_or(error.message.clone())
                );
            }
            None => {
                checks["visitRequests"] = json!(format!("ok ({})", requests.len()));
            }
        }
    }
    let mode = state.store.lock().expect("store lock").mode();
    json_response(200, json!({ "ok": true, "mode": mode, "checks": checks }))
}

fn handle_api(store: &mut Backend, ctx: &Ctx) -> Response {
    let method = ctx.method.as_str();
    let path = ctx.path.as_str();

    if method == "POST" && path == "/api/login" {
        return handle_login(store, ctx, false);
    }
    if method == "POST" && path == "/api/admin/login" {
        return handle_login(store, ctx, true);
    }
    if method == "POST" && path == "/api/logout" {
        return json_cookie(
            200,
            json!({ "ok": true }),
            session::clear_session_cookie(),
        );
    }
    if method == "GET" && path == "/api/session" {
        let user = get_session(store, ctx);
        return json_response(
            200,
            json!({ "user": user.map(|user| store::public_user(&user)).unwrap_or(Value::Null) }),
        );
    }
    if method == "GET" && path == "/api/me" {
        return match get_session(store, ctx) {
            Some(user) => json_response(200, json!({ "user": store::public_user(&user) })),
            None => json_response(401, json!({ "error": "Não autenticado." })),
        };
    }
    if method == "GET" && path == "/api/config" {
        let user = match require_auth(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        return json_response(
            200,
            json!({
                "user": store::public_user(&user),
                "rooms": ROOMS,
                "avgTimes": AVG_TIMES,
                "machines": store.list_machines(),
                "breaks": dates::breaks(),
                "availability": dates::availability(),
                "weeks": dates::weeks(),
                "today": dates::today()
            }),
        );
    }

    if method == "GET" && path == "/api/bookings" {
        if let Err(response) = require_staff(store, ctx) {
            return response;
        }
        let Some(week_start) = ctx.query("week") else {
            return json_response(400, json!({ "error": "Informe a semana desejada." }));
        };
        let weeks = dates::weeks();
        let Some(week) = weeks
            .as_array()
            .and_then(|list| list.iter().find(|week| week.get("start").and_then(Value::as_str) == Some(week_start)))
        else {
            return json_response(400, json!({ "error": "Semana fora do período disponível." }));
        };
        let dates_list: Vec<String> = week
            .get("days")
            .and_then(Value::as_array)
            .map(|days| {
                days.iter()
                    .filter_map(|day| day.get("date").and_then(Value::as_str).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let bookings = sort_bookings(store.list_bookings_by_dates(&dates_list));
        return json_response(200, json!({ "week": week, "bookings": bookings }));
    }
    if method == "POST" && path == "/api/bookings" {
        let user = match require_staff(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        return handle_create_booking(store, ctx, &user);
    }
    if method == "DELETE" {
        if let Some(id) = path.strip_prefix("/api/bookings/").filter(|rest| !rest.contains('/')) {
            let user = match require_staff(store, ctx) {
                Ok(user) => user,
                Err(response) => return response,
            };
            let Some(booking) = store.find_booking(id) else {
                return json_response(404, json!({ "error": "Agendamento não encontrado." }));
            };
            if user.get("role").and_then(Value::as_str) != Some("admin")
                && booking.get("userId").and_then(Value::as_str)
                    != user.get("id").and_then(Value::as_str)
            {
                return json_response(
                    403,
                    json!({ "error": "Você só pode cancelar os seus próprios agendamentos." }),
                );
            }
            if let Some(id) = booking.get("id").and_then(Value::as_str) {
                store.delete_booking(id);
            }
            return json_response(200, json!({ "ok": true }));
        }
    }

    if method == "GET" && path == "/api/student-visits" {
        let user = match require_staff(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        let user_id = user.get("id").and_then(Value::as_str).unwrap_or("");
        let visits = sort_visits(store.list_visits_by_user(user_id));
        return json_response(200, json!({ "visits": visits }));
    }
    if method == "POST" && path == "/api/student-visits" {
        let user = match require_staff(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        return handle_create_visit(store, ctx, &user);
    }
    if method == "DELETE" {
        if let Some(id) = path
            .strip_prefix("/api/student-visits/")
            .filter(|rest| !rest.contains('/'))
        {
            let user = match require_staff(store, ctx) {
                Ok(user) => user,
                Err(response) => return response,
            };
            let Some(visit) = store.find_visit(id) else {
                return json_response(404, json!({ "error": "Registro não encontrado." }));
            };
            if user.get("role").and_then(Value::as_str) != Some("admin")
                && visit.get("userId").and_then(Value::as_str)
                    != user.get("id").and_then(Value::as_str)
            {
                return json_response(
                    403,
                    json!({ "error": "Você só pode excluir os seus próprios registros." }),
                );
            }
            if let Some(id) = visit.get("id").and_then(Value::as_str) {
                store.delete_visit(id);
            }
            return json_response(200, json!({ "ok": true }));
        }
    }

    if method == "GET" && path == "/api/student-visit-requests" {
        let user = match require_staff(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        let user_id = user.get("id").and_then(Value::as_str).unwrap_or("");
        let requests = sort_visit_requests(store.list_visit_requests_by_user(user_id));
        return json_response(200, json!({ "requests": requests }));
    }
    if method == "POST" {
        if let Some(id) = path
            .strip_prefix("/api/student-visit-requests/")
            .and_then(|rest| rest.strip_suffix("/seen"))
            .filter(|rest| !rest.contains('/'))
        {
            let user = match require_staff(store, ctx) {
                Ok(user) => user,
                Err(response) => return response,
            };
            let Some(request) = store.find_visit_request(id) else {
                return json_response(404, json!({ "error": "Solicitação não encontrada." }));
            };
            if user.get("role").and_then(Value::as_str) != Some("admin")
                && request.get("userId").and_then(Value::as_str)
                    != user.get("id").and_then(Value::as_str)
            {
                return json_response(
                    403,
                    json!({ "error": "Sem permissão para esta solicitação." }),
                );
            }
            if request.get("status").and_then(Value::as_str) == Some("pending") {
                return json_response(
                    409,
                    json!({ "error": "Esta solicitação ainda está aguardando resposta." }),
                );
            }
            let updated = store.mark_visit_request_seen(id);
            return json_response(200, json!({ "request": updated }));
        }
    }

    if method == "POST" && path == "/api/students/register" {
        return handle_register(store, ctx);
    }

    if method == "GET" && path == "/api/admin/students" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let status = ctx.query("status").unwrap_or("pending");
        let mut students: Vec<Value> = store
            .list_users()
            .into_iter()
            .filter(|user| user.get("role").and_then(Value::as_str) == Some("student"))
            .filter(|user| {
                status == "all"
                    || text_value(user.get("status")).eq_ignore_ascii_case(status)
            })
            .collect();
        students.sort_by(|a, b| {
            text_value(b.get("createdAt")).cmp(&text_value(a.get("createdAt")))
        });
        let students: Vec<Value> = students.iter().map(store::public_user).collect();
        return json_response(200, json!({ "students": students }));
    }
    if method == "POST" {
        if let Some(rest) = path.strip_prefix("/api/admin/students/") {
            let mut parts = rest.split('/');
            let id = parts.next().unwrap_or("");
            let action = parts.next().unwrap_or("");
            if !id.is_empty()
                && !id.contains('/')
                && matches!(action, "approve" | "reject")
                && parts.next().is_none()
            {
                if let Err(response) = require_admin(store, ctx) {
                    return response;
                }
                let Some(student) = store.find_user_by_id(id) else {
                    return json_response(404, json!({ "error": "Cadastro de aluno não encontrado." }));
                };
                if student.get("role").and_then(Value::as_str) != Some("student") {
                    return json_response(404, json!({ "error": "Cadastro de aluno não encontrado." }));
                }
                let updated = store.update_user_status(
                    id,
                    if action == "approve" { "active" } else { "rejected" },
                );
                return json_response(
                    200,
                    json!({ "student": updated.map(|user| store::public_user(&user)) }),
                );
            }
        }
    }

    if method == "GET" && path == "/api/posts" {
        let user = match require_auth(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        let users = users_by_id(store);
        let user_id = user.get("id").and_then(Value::as_str).unwrap_or("");
        let posts: Vec<Value> = store
            .list_posts(None)
            .into_iter()
            .filter(|post| {
                post.get("status").and_then(Value::as_str) == Some("published")
                    || post.get("authorId").and_then(Value::as_str) == Some(user_id)
                    || post.get("coauthorId").and_then(Value::as_str) == Some(user_id)
                    || user.get("role").and_then(Value::as_str) == Some("admin")
            })
            .map(|post| post_view(&post, &users, &user))
            .collect();
        return json_response(200, json!({ "posts": posts }));
    }
    if method == "POST" && path == "/api/posts" {
        return handle_create_post(store, ctx);
    }

    if let Some(rest) = path.strip_prefix("/api/posts/") {
        let mut parts = rest.split('/');
        let id = parts.next().unwrap_or("");
        let action = parts.next().unwrap_or("");
        if !id.is_empty()
            && !id.contains('/')
            && matches!(action, "like" | "comments" | "share" | "coauthor")
            && parts.next().is_none()
        {
            return handle_post_action(store, ctx, id, action);
        }
        if method == "DELETE" && !id.is_empty() && !id.contains('/') && action.is_empty() {
            let user = match require_auth(store, ctx) {
                Ok(user) => user,
                Err(response) => return response,
            };
            let Some(post) = store.find_post(id) else {
                return json_response(404, json!({ "error": "Publicação não encontrada." }));
            };
            if post.get("authorId").and_then(Value::as_str)
                != user.get("id").and_then(Value::as_str)
                && user.get("role").and_then(Value::as_str) != Some("admin")
            {
                return json_response(
                    403,
                    json!({ "error": "Você só pode excluir as suas próprias publicações." }),
                );
            }
            // shortcut: apagar o post não remove as fotos do bucket (só a recusa remove), quando houver demanda.
            store.delete_post(id);
            return json_response(200, json!({ "ok": true }));
        }
    }

    if method == "GET" && path == "/api/admin/posts" {
        let user = match require_admin(store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        let status = ctx.query("status").unwrap_or("pending");
        let users = users_by_id(store);
        let posts = store
            .list_posts(if status == "all" { None } else { Some(status) })
            .into_iter()
            .map(|post| post_view(&post, &users, &user))
            .collect::<Vec<_>>();
        return json_response(200, json!({ "posts": posts }));
    }
    if method == "POST" {
        if let Some(rest) = path.strip_prefix("/api/admin/posts/") {
            let mut parts = rest.split('/');
            let id = parts.next().unwrap_or("");
            let action = parts.next().unwrap_or("");
            if !id.is_empty()
                && !id.contains('/')
                && matches!(action, "approve" | "reject")
                && parts.next().is_none()
            {
                let user = match require_admin(store, ctx) {
                    Ok(user) => user,
                    Err(response) => return response,
                };
                let Some(post) = store.find_post(id) else {
                    return json_response(404, json!({ "error": "Publicação não encontrada." }));
                };
                let rejecting = action == "reject";
                let status = if rejecting { "rejected" } else { "published" };
                if rejecting {
                    delete_post_images(&post);
                }
                let mut patch = Map::new();
                patch.insert("status".into(), json!(status));
                if rejecting {
                    // As fotos foram apagadas do Storage: some com as referências.
                    patch.insert("images".into(), json!([]));
                    patch.insert("imageUrl".into(), json!(""));
                }
                let Some(updated) = store.update_post(
                    post.get("id").and_then(Value::as_str).unwrap_or(id),
                    patch,
                ) else {
                    return json_response(404, json!({ "error": "Publicação não encontrada." }));
                };
                let users = users_by_id(store);
                return json_response(
                    200,
                    json!({ "post": post_view(&updated, &users, &user) }),
                );
            }
        }
    }

    if method == "GET" && path == "/api/device/visit-requests/pending" {
        if let Err(response) = require_device(ctx) {
            return response;
        }
        let mut pending: Vec<Value> = store
            .list_all_visit_requests()
            .into_iter()
            .filter(|request| request.get("status").and_then(Value::as_str) == Some("pending"))
            .collect();
        pending.sort_by(|a, b| {
            text_value(a.get("createdAt")).cmp(&text_value(b.get("createdAt")))
        });
        let request = pending.first().map(|request| {
            json!({
                "id": request.get("id"),
                "userName": request.get("userName"),
                "room": request.get("room"),
                "purpose": request.get("purpose"),
                "students": request.get("students"),
                "time": dates::zoned_time_label(request.get("createdAt").and_then(Value::as_str).unwrap_or("")),
                "createdAt": request.get("createdAt")
            })
        });
        return json_response(200, json!({ "request": request.unwrap_or(Value::Null) }));
    }
    if method == "GET" && path == "/api/device/bookings/today" {
        if let Err(response) = require_device(ctx) {
            return response;
        }
        let today = dates::today();
        let mut bookings: Vec<Value> = store.list_bookings_by_dates(&[today.clone()]);
        bookings.sort_by(|a, b| {
            text_value(a.get("start")).cmp(&text_value(b.get("start")))
        });
        let bookings: Vec<Value> = bookings
            .iter()
            .map(|booking| {
                json!({
                    "room": booking.get("room"),
                    "start": booking.get("start"),
                    "end": booking.get("end"),
                    "students": booking.get("students"),
                    "purpose": booking.get("purpose"),
                    "machineName": booking.get("machineName"),
                    "teacher": booking.get("userName")
                })
            })
            .collect();
        return json_response(200, json!({ "date": today, "bookings": bookings }));
    }
    if method == "POST" {
        if let Some(id) = path
            .strip_prefix("/api/device/visit-requests/")
            .and_then(|rest| rest.strip_suffix("/decision"))
            .filter(|rest| !rest.contains('/'))
        {
            if let Err(response) = require_device(ctx) {
                return response;
            }
            let body = match ctx.json_body() {
                Ok(body) => body,
                Err(response) => return response,
            };
            let decision = text_value(body.get("decision"));
            if decision != "accept" && decision != "decline" {
                return json_response(
                    400,
                    json!({ "error": "Decisão inválida. Use accept ou decline." }),
                );
            }
            let Some(request) = store.find_visit_request(id) else {
                return json_response(404, json!({ "error": "Solicitação não encontrada." }));
            };
            if request.get("status").and_then(Value::as_str) != Some("pending") {
                return json_response(
                    409,
                    json!({ "error": "Esta solicitação já foi respondida." }),
                );
            }
            if decision == "accept" {
                store.create_visit(vec![
                    ("userId", request.get("userId").cloned().unwrap_or(Value::Null)),
                    ("userName", request.get("userName").cloned().unwrap_or(Value::Null)),
                    ("userLogin", request.get("userLogin").cloned().unwrap_or(Value::Null)),
                    ("room", request.get("room").cloned().unwrap_or(Value::Null)),
                    ("purpose", request.get("purpose").cloned().unwrap_or(Value::Null)),
                    ("students", request.get("students").cloned().unwrap_or(Value::Null)),
                    ("avgTime", request.get("avgTime").cloned().unwrap_or(Value::Null)),
                ]);
            }
            let status = if decision == "accept" { "accepted" } else { "declined" };
            let Some(_) = store.decide_visit_request(id, status) else {
                return json_response(
                    409,
                    json!({ "error": "Esta solicitação já foi respondida." }),
                );
            };
            return json_response(200, json!({ "ok": true, "status": status }));
        }
    }

    if method == "GET" && path == "/api/admin/overview" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let today = dates::today();
        let all_bookings = store.list_all_bookings();
        let all_visits = store.list_all_visits();
        let machines = store.list_machines();
        let users = store.list_users();
        let upcoming_all: Vec<Value> = all_bookings
            .iter()
            .filter(|booking| text_value(booking.get("date")) >= today)
            .cloned()
            .collect();
        let upcoming = sort_bookings(upcoming_all);
        let recent_visits: Vec<Value> = sort_visits(all_visits.clone()).into_iter().take(8).collect();
        let total_students: i64 = all_visits
            .iter()
            .map(|visit| js_number(visit.get("students")) as i64)
            .sum();
        return json_response(
            200,
            json!({
                "stats": {
                    "totalBookings": all_bookings.len(),
                    "upcomingBookings": upcoming.len(),
                    "studentVisits": all_visits.len(),
                    "totalStudents": total_students,
                    "machines": machines.len(),
                    "users": users.len()
                },
                "upcoming": upcoming.into_iter().take(8).collect::<Vec<_>>(),
                "recentVisits": recent_visits
            }),
        );
    }
    if method == "GET" && path == "/api/admin/bookings" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        return json_response(
            200,
            json!({ "bookings": sort_bookings(store.list_all_bookings()) }),
        );
    }
    if method == "POST" {
        if let Some(id) = path
            .strip_prefix("/api/admin/bookings/")
            .and_then(|rest| rest.strip_suffix("/done"))
            .filter(|rest| !rest.contains('/'))
        {
            if let Err(response) = require_admin(store, ctx) {
                return response;
            }
            let Some(booking) = store.find_booking(id) else {
                return json_response(404, json!({ "error": "Agendamento não encontrado." }));
            };
            let mut patch = Map::new();
            patch.insert("doneAt".into(), json!(dates::now_iso()));
            let updated = store.update_booking(booking.get("id").and_then(Value::as_str).unwrap_or(id), patch);
            return json_response(200, json!({ "booking": updated }));
        }
    }
    if method == "GET" && path == "/api/admin/student-visits" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let today = dates::today();
        let mut visits = sort_visits(store.list_all_visits());
        if ctx.query("scope") == Some("today") {
            visits.retain(|visit| {
                dates::zoned_date_key(visit.get("createdAt").and_then(Value::as_str).unwrap_or(""))
                    == today
            });
        }
        return json_response(200, json!({ "visits": visits, "today": today }));
    }
    if method == "GET" && path == "/api/admin/notifications" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let now_ms = dates::now_ms();
        let now_iso = dates::now_iso();
        let since = ctx
            .query("since")
            .filter(|value| !value.is_empty())
            .and_then(dates::parse_ms);
        let from = match since {
            None => now_ms,
            Some(value) => value.max(now_ms - 24 * 60 * 60 * 1000),
        };
        let bookings = store.list_all_bookings();
        let requests = store.list_all_visit_requests_safely();
        let mut items: Vec<Value> = Vec::new();
        for booking in &bookings {
            let created = text_value(booking.get("createdAt"));
            let Some(at) = dates::parse_ms(&created) else {
                continue;
            };
            if at <= from || at > now_ms {
                continue;
            }
            items.push(json!({
                "id": booking.get("id"),
                "type": "booking",
                "at": created,
                "userName": booking.get("userName"),
                "room": booking.get("room"),
                "date": booking.get("date"),
                "startTime": booking.get("start"),
                "endTime": booking.get("end"),
                "students": booking.get("students"),
                "machineName": booking.get("machineName").cloned().unwrap_or(Value::Null)
            }));
        }
        for request in &requests {
            if request.get("status").and_then(Value::as_str) == Some("pending") {
                items.push(json!({
                    "id": request.get("id"),
                    "type": "visit-request",
                    "at": request.get("createdAt"),
                    "userName": request.get("userName"),
                    "room": request.get("room"),
                    "students": request.get("students"),
                    "purpose": request.get("purpose"),
                    "avgTime": request.get("avgTime"),
                    "time": dates::zoned_time_label(request.get("createdAt").and_then(Value::as_str).unwrap_or(""))
                }));
                continue;
            }
            let decided_at = text_value(request.get("decidedAt"));
            let Some(decided) = dates::parse_ms(&decided_at) else {
                continue;
            };
            if decided <= from || decided > now_ms {
                continue;
            }
            items.push(json!({
                "id": request.get("id"),
                "type": "visit-decision",
                "at": decided_at,
                "status": request.get("status"),
                "userName": request.get("userName"),
                "room": request.get("room"),
                "students": request.get("students"),
                "time": dates::zoned_time_label(&decided_at)
            }));
        }
        items.sort_by_key(|item| dates::parse_ms(&text_value(item.get("at"))).unwrap_or(0));
        let keep = items.len().saturating_sub(20);
        let items: Vec<Value> = items.into_iter().skip(keep).collect();
        return json_response(200, json!({ "items": items, "now": now_iso }));
    }

    if method == "GET" && path == "/api/admin/machines" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        return json_response(200, json!({ "machines": store.list_machines() }));
    }
    if method == "POST" && path == "/api/admin/machines" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let body = match ctx.json_body() {
            Ok(body) => body,
            Err(response) => return response,
        };
        let name = clean_text(body.get("name"), 80);
        if name.len() < 2 {
            return json_response(400, json!({ "error": "Informe o nome da máquina." }));
        }
        return match store.create_machine(&name) {
            Ok(machine) => json_response(201, json!({ "machine": machine })),
            Err(()) => conflict(),
        };
    }
    if let Some(id) = path
        .strip_prefix("/api/admin/machines/")
        .filter(|rest| !rest.contains('/'))
    {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let Some(machine) = store.find_machine(id) else {
            return json_response(404, json!({ "error": "Máquina não encontrada." }));
        };
        if method == "PATCH" {
            let body = match ctx.json_body() {
                Ok(body) => body,
                Err(response) => return response,
            };
            let name = clean_text(body.get("name"), 80);
            if name.len() < 2 {
                return json_response(400, json!({ "error": "Informe o nome da máquina." }));
            }
            let machine_id = machine.get("id").and_then(Value::as_str).unwrap_or(id);
            return match store.rename_machine(machine_id, &name) {
                Ok(Some(updated)) => json_response(200, json!({ "machine": updated })),
                Ok(None) => json_response(404, json!({ "error": "Máquina não encontrada." })),
                Err(()) => conflict(),
            };
        }
        if method == "DELETE" {
            store.delete_machine(machine.get("id").and_then(Value::as_str).unwrap_or(id));
            return json_response(200, json!({ "ok": true }));
        }
    }

    if method == "GET" && path == "/api/admin/users" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let users: Vec<Value> = store
            .list_users()
            .iter()
            .map(|user| {
                let mut value = store::public_user(user);
                if let Some(object) = value.as_object_mut() {
                    object.insert(
                        "createdAt".into(),
                        user.get("createdAt").cloned().unwrap_or(Value::Null),
                    );
                }
                value
            })
            .collect();
        return json_response(200, json!({ "users": users }));
    }
    if method == "POST" && path == "/api/admin/users" {
        if let Err(response) = require_admin(store, ctx) {
            return response;
        }
        let body = match ctx.json_body() {
            Ok(body) => body,
            Err(response) => return response,
        };
        let name = clean_text(body.get("name"), 80);
        let username = clean_text(body.get("username"), 40);
        let password = text_value(body.get("password"));
        if name.len() < 2 {
            return json_response(400, json!({ "error": "Informe o nome do usuário." }));
        }
        if !valid_username(&username, 3, 40) {
            return json_response(
                400,
                json!({ "error": "O usuário deve ter de 3 a 40 caracteres (letras, números, ponto, hífen ou sublinhado)." }),
            );
        }
        if password.len() < 4 {
            return json_response(
                400,
                json!({ "error": "A senha deve ter pelo menos 4 caracteres." }),
            );
        }
        return match store.create_user(
            &name,
            &username,
            &session::hash_password(&password),
            "user",
            "active",
            "",
            "",
            "",
        ) {
            Ok(user) => json_response(201, json!({ "user": store::public_user(&user) })),
            Err(()) => conflict(),
        };
    }
    if method == "PATCH" {
        if let Some(id) = path
            .strip_prefix("/api/admin/users/")
            .and_then(|rest| rest.strip_suffix("/password"))
            .filter(|rest| !rest.contains('/'))
        {
            if let Err(response) = require_admin(store, ctx) {
                return response;
            }
            let Some(user) = store.find_user_by_id(id) else {
                return json_response(404, json!({ "error": "Usuário não encontrado." }));
            };
            let body = match ctx.json_body() {
                Ok(body) => body,
                Err(response) => return response,
            };
            let password = text_value(body.get("password"));
            if password.len() < 4 {
                return json_response(
                    400,
                    json!({ "error": "A nova senha deve ter pelo menos 4 caracteres." }),
                );
            }
            store.update_user_password(
                user.get("id").and_then(Value::as_str).unwrap_or(id),
                &session::hash_password(&password),
            );
            return json_response(200, json!({ "ok": true }));
        }
    }
    if method == "DELETE" {
        if let Some(id) = path
            .strip_prefix("/api/admin/users/")
            .filter(|rest| !rest.contains('/'))
        {
            let current = match require_admin(store, ctx) {
                Ok(user) => user,
                Err(response) => return response,
            };
            let Some(user) = store.find_user_by_id(id) else {
                return json_response(404, json!({ "error": "Usuário não encontrado." }));
            };
            if user.get("id") == current.get("id") {
                return json_response(
                    400,
                    json!({ "error": "Você não pode excluir a sua própria conta." }),
                );
            }
            if user.get("role").and_then(Value::as_str) == Some("admin") {
                return json_response(
                    400,
                    json!({ "error": "Contas administrativas não podem ser excluídas por aqui." }),
                );
            }
            store.delete_user(user.get("id").and_then(Value::as_str).unwrap_or(id));
            return json_response(200, json!({ "ok": true }));
        }
    }

    json_response(404, json!({ "error": "Rota não encontrada." }))
}

fn conflict() -> Response {
    json_response(
        409,
        json!({ "error": "Já existe um registro com esses dados." }),
    )
}

// Espelha o try/catch de topo do server.js: erro de store vira 500 com a dica
// de configuração/migração, e um código PostgREST quando existir.
fn store_error_response(error: &crate::supabase::StoreError) -> Response {
    if error.code == "23505" {
        return conflict();
    }
    let mut payload = Map::new();
    payload.insert(
        "error".into(),
        json!(crate::supabase::hint(error).unwrap_or_else(|| "Erro interno do servidor.".to_string())),
    );
    if !error.code.is_empty() {
        payload.insert("code".into(), json!(error.code));
    }
    json_response(500, Value::Object(payload))
}

fn valid_username(value: &str, min: usize, max: usize) -> bool {
    let len = value.chars().count();
    len >= min
        && len <= max
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn handle_login(store: &mut Backend, ctx: &Ctx, admin_only: bool) -> Response {
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let username = clean_text(body.get("username"), 40).to_lowercase();
    let password = text_value(body.get("password"));
    if username.is_empty() || password.is_empty() {
        return json_response(400, json!({ "error": "Informe usuário e senha." }));
    }
    let Some(user) = store.find_user_by_username(&username) else {
        return json_response(401, json!({ "error": "Usuário ou senha inválidos." }));
    };
    if !session::verify_password(&password, &text_value(user.get("passwordHash"))) {
        return json_response(401, json!({ "error": "Usuário ou senha inválidos." }));
    }
    match user.get("status").and_then(Value::as_str).unwrap_or("active") {
        "pending" => {
            return json_response(
                403,
                json!({ "error": "Cadastro aguardando aprovação do administrador. Tente novamente depois." }),
            );
        }
        "rejected" => {
            return json_response(
                403,
                json!({ "error": "Este cadastro não foi aprovado. Procure o administrador do Fab Lab." }),
            );
        }
        _ => {}
    }
    if admin_only && user.get("role").and_then(Value::as_str) != Some("admin") {
        return json_response(
            403,
            json!({ "error": "Esta conta não possui acesso administrativo." }),
        );
    }
    let role = user.get("role").and_then(Value::as_str).unwrap_or("");
    let redirect = match role {
        "admin" => "/admin/dashboard",
        "student" => "/projetos",
        _ => "/app",
    };
    json_cookie(
        200,
        json!({ "user": store::public_user(&user), "redirect": redirect }),
        session::create_session_cookie(&user),
    )
}

fn handle_create_booking(store: &mut Backend, ctx: &Ctx, session_user: &Value) -> Response {
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let date = text_value(body.get("date"));
    let room = clean_text(body.get("room"), 5).to_uppercase();
    let purpose = clean_text(body.get("purpose"), 200);
    let students = js_number(body.get("students"));
    let machine_id = clean_text(body.get("machineId"), 80);

    let all_days: Vec<Value> = dates::weeks()
        .as_array()
        .map(|weeks| {
            weeks
                .iter()
                .flat_map(|week| week.get("days").and_then(Value::as_array).cloned().unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    let Some(day) = all_days
        .iter()
        .find(|day| day.get("date").and_then(Value::as_str) == Some(date.as_str()))
    else {
        return json_response(
            400,
            json!({ "error": "Esta data está fora do período de 4 semanas da agenda." }),
        );
    };
    if day.get("past").and_then(Value::as_bool) == Some(true) {
        return json_response(
            400,
            json!({ "error": "Não é possível agendar em uma data que já passou." }),
        );
    }
    let body_slots = match body.get("slots").and_then(Value::as_array) {
        Some(slots) if !slots.is_empty() => slots.clone(),
        _ => {
            return json_response(
                400,
                json!({ "error": "Selecione pelo menos um bloco de horário." }),
            );
        }
    };
    if !is_valid_room(&room) {
        return json_response(400, json!({ "error": "Selecione uma turma válida." }));
    }
    if purpose.len() < 3 {
        return json_response(400, json!({ "error": "Informe o motivo do agendamento." }));
    }
    if !is_integer(students) || students < 1.0 || students > 80.0 {
        return json_response(
            400,
            json!({ "error": "A quantidade de alunos deve estar entre 1 e 80." }),
        );
    }

    let day_key = day.get("key").and_then(Value::as_str).unwrap_or("mon");
    let available = dates::make_slots(day_key);
    let mut selected: Vec<Value> = Vec::new();
    for item in &body_slots {
        let start = text_value(item.get("start"));
        let Some(slot) = available
            .iter()
            .find(|slot| slot.get("start").and_then(Value::as_str) == Some(start.as_str()))
        else {
            return json_response(
                400,
                json!({ "error": "Um dos horários selecionados não está disponível neste dia." }),
            );
        };
        let slot_start = slot.get("start").and_then(Value::as_str).unwrap_or("");
        if dates::is_slot_in_past(&date, slot_start) {
            return json_response(
                400,
                json!({ "error": "Um dos horários selecionados já passou. Escolha um horário futuro." }),
            );
        }
        if !selected
            .iter()
            .any(|candidate| candidate.get("start") == slot.get("start"))
        {
            selected.push(slot.clone());
        }
    }
    selected.sort_by_key(|slot| {
        dates::to_minutes(slot.get("start").and_then(Value::as_str).unwrap_or(""))
    });
    for index in 1..selected.len() {
        if selected[index - 1].get("end") != selected[index].get("start") {
            return json_response(
                400,
                json!({ "error": "Os tempos escolhidos precisam ser consecutivos." }),
            );
        }
    }
    let same_day = store.list_bookings_by_dates(&[date.clone()]);
    let conflict = selected.iter().any(|slot| {
        same_day.iter().any(|booking| {
            booking
                .get("slots")
                .and_then(Value::as_array)
                .map(|booked| {
                    booked.iter().any(|booked| {
                        overlaps(
                            slot.get("start").and_then(Value::as_str).unwrap_or(""),
                            slot.get("end").and_then(Value::as_str).unwrap_or(""),
                            booked.get("start").and_then(Value::as_str).unwrap_or(""),
                            booked.get("end").and_then(Value::as_str).unwrap_or(""),
                        )
                    })
                })
                .unwrap_or(false)
        })
    });
    if conflict {
        return json_response(
            409,
            json!({ "error": "Um ou mais horários já estão ocupados. Atualize a agenda e tente novamente." }),
        );
    }
    let machine = if machine_id.is_empty() {
        None
    } else {
        match store.find_machine(&machine_id) {
            Some(machine) => Some(machine),
            None => {
                return json_response(
                    400,
                    json!({ "error": "A máquina selecionada não existe mais. Atualize a página." }),
                );
            }
        }
    };
    let first = selected.first();
    let last = selected.last();
    let start_value = first
        .and_then(|slot| slot.get("start"))
        .cloned()
        .unwrap_or(Value::Null);
    let end_value = last
        .and_then(|slot| slot.get("end"))
        .cloned()
        .unwrap_or(Value::Null);
    let booking = store.create_booking(vec![
        ("userId", session_user.get("id").cloned().unwrap_or(Value::Null)),
        ("userName", session_user.get("name").cloned().unwrap_or(Value::Null)),
        ("userLogin", session_user.get("username").cloned().unwrap_or(Value::Null)),
        ("date", json!(date)),
        ("weekStart", day.get("weekStart").cloned().unwrap_or(Value::Null)),
        ("dayKey", json!(day_key)),
        ("slots", Value::Array(selected)),
        ("start", start_value),
        ("end", end_value),
        ("room", json!(room)),
        ("students", json!(students as i64)),
        ("purpose", json!(purpose)),
        (
            "machineId",
            machine
                .as_ref()
                .and_then(|machine| machine.get("id"))
                .cloned()
                .unwrap_or(Value::Null),
        ),
        (
            "machineName",
            machine
                .as_ref()
                .and_then(|machine| machine.get("name"))
                .cloned()
                .unwrap_or(Value::Null),
        ),
    ]);
    json_response(201, json!({ "booking": booking }))
}

fn handle_create_visit(store: &mut Backend, ctx: &Ctx, session_user: &Value) -> Response {
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let room = clean_text(body.get("room"), 5).to_uppercase();
    let purpose = clean_text(body.get("purpose"), 100);
    let students = js_number(body.get("students"));
    let avg_time = clean_text(body.get("avgTime"), 30);
    if !is_valid_room(&room) {
        return json_response(400, json!({ "error": "Selecione uma turma válida." }));
    }
    if purpose.len() < 2 {
        return json_response(
            400,
            json!({ "error": "Informe o propósito do envio de alunos." }),
        );
    }
    if !is_integer(students) || students < 1.0 || students > 80.0 {
        return json_response(
            400,
            json!({ "error": "A quantidade de alunos deve estar entre 1 e 80." }),
        );
    }
    if !AVG_TIMES.contains(&avg_time.as_str()) {
        return json_response(400, json!({ "error": "Selecione um tempo médio válido." }));
    }
    let request = store.create_visit_request(vec![
        ("userId", session_user.get("id").cloned().unwrap_or(Value::Null)),
        ("userName", session_user.get("name").cloned().unwrap_or(Value::Null)),
        ("userLogin", session_user.get("username").cloned().unwrap_or(Value::Null)),
        ("room", json!(room)),
        ("purpose", json!(purpose)),
        ("students", json!(students as i64)),
        ("avgTime", json!(avg_time)),
    ]);
    json_response(202, json!({ "request": request, "pending": true }))
}

fn handle_register(store: &mut Backend, ctx: &Ctx) -> Response {
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let name = clean_text(body.get("name"), 80);
    let username = clean_text(body.get("username"), 40).to_lowercase();
    let rm = clean_text(body.get("rm"), 20);
    let password = text_value(body.get("password"));
    let bio = clean_text(body.get("bio"), 200);
    let github = clean_text(body.get("github"), 120);

    if name.chars().count() < 2 {
        return json_response(
            400,
            json!({ "error": "Informe o nome completo do aluno." }),
        );
    }
    if !valid_username(&username, 3, 30) {
        return json_response(
            400,
            json!({ "error": "O nome de usuário deve ter de 3 a 30 caracteres (letras, números, ponto, hífen ou sublinhado)." }),
        );
    }
    if !(2..=20).contains(&rm.chars().count())
        || !rm.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return json_response(
            400,
            json!({ "error": "Informe um RM válido (somente letras e números)." }),
        );
    }
    if password.chars().count() < 6 {
        return json_response(
            400,
            json!({ "error": "A senha deve ter pelo menos 6 caracteres." }),
        );
    }
    if !github.is_empty() && !valid_github(&github) {
        return json_response(
            400,
            json!({ "error": "Informe um GitHub válido (usuário ou link)." }),
        );
    }
    match store.create_user(
        &name,
        &username,
        &session::hash_password(&password),
        "student",
        "pending",
        &rm,
        &bio,
        &github,
    ) {
        Ok(_) => json_response(201, json!({ "ok": true, "pending": true })),
        Err(()) => conflict(),
    }
}

fn valid_github(value: &str) -> bool {
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .unwrap_or(value);
    !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

fn handle_create_post(store: &mut Backend, ctx: &Ctx) -> Response {
    let user = match require_auth(store, ctx) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let title = clean_text(body.get("title"), 140);
    let text = clean_text(body.get("body"), 3000);
    let images_source: Vec<Value> = match body.get("images").and_then(Value::as_array) {
        Some(images) => images.clone(),
        None => match body.get("imageUrl") {
            Some(Value::String(url)) => vec![json!(url)],
            _ => Vec::new(),
        },
    };
    let images: Vec<Value> = images_source
        .iter()
        .map(|value| json!(text_value(Some(value)).trim()))
        .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()))
        .collect();

    if title.chars().count() < 3 {
        return json_response(
            400,
            json!({ "error": "Dê um título de pelo menos 3 caracteres ao projeto." }),
        );
    }
    if text.is_empty() && images.is_empty() {
        return json_response(
            400,
            json!({ "error": "Escreva sobre o projeto ou envie uma imagem." }),
        );
    }
    if images.len() > 5 {
        return json_response(
            400,
            json!({ "error": "Cada projeto aceita no máximo 5 imagens." }),
        );
    }
    for image in &images {
        let Some(url) = image.as_str() else {
            return json_response(
                400,
                json!({ "error": "A imagem precisa ser um link https válido." }),
            );
        };
        if !url.starts_with("https://") || url.len() <= 8 {
            return json_response(
                400,
                json!({ "error": "A imagem precisa ser um link https válido." }),
            );
        }
    }
    let image_url = images
        .first()
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let status = if is_staff(&user) { "published" } else { "pending" };
    let post = store.create_post(
        user.get("id").and_then(Value::as_str).unwrap_or(""),
        &title,
        &text,
        &image_url,
        &images,
        status,
    );
    let users = users_by_id(store);
    json_response(201, json!({ "post": post_view(&post, &users, &user) }))
}

fn handle_post_action(store: &mut Backend, ctx: &Ctx, id: &str, action: &str) -> Response {
    let user = match require_auth(store, ctx) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let Some(post) = store.find_post(id) else {
        return json_response(404, json!({ "error": "Publicação não encontrada." }));
    };
    let user_id = user.get("id").and_then(Value::as_str).unwrap_or("");
    let post_id = post.get("id").and_then(Value::as_str).unwrap_or(id);
    let is_own = post.get("authorId").and_then(Value::as_str) == Some(user_id)
        || post.get("coauthorId").and_then(Value::as_str) == Some(user_id);
    let can_see = post.get("status").and_then(Value::as_str) == Some("published")
        || is_own
        || user.get("role").and_then(Value::as_str) == Some("admin");
    if !can_see {
        return json_response(404, json!({ "error": "Publicação não encontrada." }));
    }
    if action == "like" {
        if ctx.method != "POST" {
            return json_response(405, json!({ "error": "Método não permitido." }));
        }
        let result = store.toggle_like(post_id, user_id);
        return json_response(200, result.unwrap_or(Value::Null));
    }
    if action == "share" {
        if ctx.method != "POST" {
            return json_response(405, json!({ "error": "Método não permitido." }));
        }
        let Some(result) = store.add_share(post_id, user_id) else {
            return json_response(404, json!({ "error": "Publicação não encontrada." }));
        };
        let mut payload = result;
        if let Some(object) = payload.as_object_mut() {
            object.insert(
                "url".into(),
                json!(format!("{}/projetos#post-{}", ctx.origin(), post_id)),
            );
        }
        return json_response(200, payload);
    }
    if action == "comments" {
        if ctx.method != "POST" {
            return json_response(405, json!({ "error": "Método não permitido." }));
        }
        let body = match ctx.json_body() {
            Ok(body) => body,
            Err(response) => return response,
        };
        let text = clean_text(body.get("body"), 500);
        if text.is_empty() {
            return json_response(400, json!({ "error": "Escreva o comentário." }));
        }
        let Some(comment) = store.create_comment(post_id, user_id, &text) else {
            return json_response(404, json!({ "error": "Publicação não encontrada." }));
        };
        let users = users_by_id(store);
        return json_response(
            201,
            json!({
                "comment": {
                    "id": comment.get("id"),
                    "body": comment.get("body"),
                    "createdAt": comment.get("createdAt"),
                    "author": store::user_profile(users.get(user_id))
                }
            }),
        );
    }
    // coauthor
    if !is_staff(&user) || post.get("authorId").and_then(Value::as_str) != Some(user_id) {
        return json_response(
            403,
            json!({ "error": "Apenas o professor dono do projeto pode compartilhar a autoria." }),
        );
    }
    if ctx.method == "DELETE" {
        let mut patch = Map::new();
        patch.insert("coauthorId".into(), Value::Null);
        let Some(updated) = store.update_post(post_id, patch) else {
            return json_response(404, json!({ "error": "Publicação não encontrada." }));
        };
        let users = users_by_id(store);
        return json_response(200, json!({ "post": post_view(&updated, &users, &user) }));
    }
    if ctx.method != "POST" {
        return json_response(405, json!({ "error": "Método não permitido." }));
    }
    let body = match ctx.json_body() {
        Ok(body) => body,
        Err(response) => return response,
    };
    let username = clean_text(body.get("username"), 40)
        .to_lowercase()
        .trim_start_matches('@')
        .to_string();
    let Some(student) = store.find_user_by_username(&username) else {
        return json_response(
            404,
            json!({ "error": "Aluno não encontrado. Confira o nome de usuário." }),
        );
    };
    if student.get("role").and_then(Value::as_str) != Some("student") {
        return json_response(
            404,
            json!({ "error": "Aluno não encontrado. Confira o nome de usuário." }),
        );
    }
    if text_value(student.get("status")) != "active" {
        return json_response(
            409,
            json!({ "error": "Este cadastro de aluno ainda não foi aprovado." }),
        );
    }
    let mut patch = Map::new();
    patch.insert("coauthorId".into(), student.get("id").cloned().unwrap_or(Value::Null));
    let Some(updated) = store.update_post(post_id, patch) else {
        return json_response(404, json!({ "error": "Publicação não encontrada." }));
    };
    let users = users_by_id(store);
    json_response(200, json!({ "post": post_view(&updated, &users, &user) }))
}

// Credenciais do Supabase Storage: as mesmas do banco, com overrides de teste.
// Variável vazia conta como ausente, igual ao `||` do Node.
fn storage_env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn storage_config() -> Option<(String, String, String)> {
    let base = storage_env("SUPABASE_STORAGE_URL")
        .or_else(|| storage_env("SUPABASE_URL").map(|url| format!("{}/storage/v1", url.trim_end_matches('/'))))
        .map(|base| base.trim_end_matches('/').to_string())
        .unwrap_or_default();
    let key = storage_env("SUPABASE_STORAGE_KEY")
        .or_else(|| storage_env("SUPABASE_SERVICE_ROLE_KEY"))
        .unwrap_or_default();
    let bucket = storage_env("SUPABASE_STORAGE_BUCKET").unwrap_or_else(|| "projects".to_string());
    if base.is_empty() || key.is_empty() {
        return None;
    }
    Some((base, key, bucket))
}

// Apaga do bucket as fotos públicas de um post. Melhor esforço: falha de
// Storage não impede a recusa.
fn delete_post_images(post: &Value) {
    let Some((base, key, bucket)) = storage_config() else {
        return;
    };
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(10))
        .build();
    let images = post
        .get("images")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for image in &images {
        let Some(url) = image.as_str() else { continue };
        // URL pública: {base}/object/public/{bucket}/{caminho}
        let Some((_, rest)) = url.split_once("/object/public/") else {
            continue;
        };
        let prefix = format!("{bucket}/");
        let Some(path) = rest.strip_prefix(&prefix) else {
            continue;
        };
        let endpoint = format!("{base}/object/{bucket}/{path}");
        let _ = agent
            .request("DELETE", &endpoint)
            .set("apikey", &key)
            .set("Authorization", &format!("Bearer {key}"))
            .call();
    }
}

async fn handle_upload(state: &AppState, ctx: &Ctx) -> Response {    let (prepared, user_id) = {
        let mut store = state.store.lock().expect("store lock");
        let user = match require_auth(&mut store, ctx) {
            Ok(user) => user,
            Err(response) => return response,
        };
        let body = match ctx.json_body() {
            Ok(body) => body,
            Err(response) => return response,
        };
        let raw = text_value(body.get("image"));
        let Some((mime, payload)) = parse_data_image(&raw) else {
            return json_response(400, json!({ "error": "Envie uma imagem JPEG, PNG ou WebP." }));
        };
        let Ok(bytes) = base64_decode(payload) else {
            return json_response(400, json!({ "error": "Envie uma imagem JPEG, PNG ou WebP." }));
        };
        if bytes.len() > 3 * 1024 * 1024 {
            return json_response(
                413,
                json!({ "error": "Imagem muito grande (máx. 3 MB depois de comprimida)." }),
            );
        }
        let Some((base, key, bucket)) = storage_config() else {
            return json_response(
                503,
                json!({ "error": "Upload de imagens não configurado. Defina SUPABASE_URL e SUPABASE_SERVICE_ROLE_KEY na Vercel." }),
            );
        };
        let extension = match mime {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => "webp",
        };
        let uid = user.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let object_path = format!("{}/{}.{}", uid, uuid::Uuid::new_v4(), extension);
        (
            Some((base, key, bucket, object_path, mime.to_string(), bytes)),
            uid,
        )
    };
    let Some((base, key, bucket, object_path, mime, bytes)) = prepared else {
        return json_response(500, json!({ "error": "Erro interno do servidor." }));
    };
    let endpoint = format!("{base}/object/{bucket}/{object_path}");
    let response = state
        .http
        .post(&endpoint)
        .header("Authorization", format!("Bearer {key}"))
        .header("apikey", key.clone())
        .header("Content-Type", mime)
        .header("Cache-Control", "max-age=31536000")
        .header("x-upsert", "false")
        .body(bytes)
        .send()
        .await;
    let response = match response {
        Ok(response) => response,
        Err(_) => {
            return json_response(
                502,
                json!({ "error": "Não foi possível falar com o Supabase Storage." }),
            );
        }
    };
    if !response.status().is_success() {
        let detail = response.text().await.unwrap_or_default();
        return json_response(
            502,
            json!({
                "error": "Falha ao enviar a imagem para o Supabase Storage.",
                "detail": detail.chars().take(200).collect::<String>()
            }),
        );
    }
    let public_base = std::env::var("SUPABASE_STORAGE_PUBLIC_URL")
        .unwrap_or_else(|_| format!("{base}/object/public/{bucket}"));
    let url = format!("{}/{object_path}", public_base.trim_end_matches('/'));
    let _ = user_id;
    json_response(200, json!({ "url": url, "displayUrl": url, "thumb": url }))
}

fn parse_data_image(raw: &str) -> Option<(&'static str, &str)> {
    for (prefix, mime) in [
        ("data:image/jpeg;base64,", "image/jpeg"),
        ("data:image/png;base64,", "image/png"),
        ("data:image/webp;base64,", "image/webp"),
    ] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            if !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
            {
                return Some((mime, rest));
            }
        }
    }
    None
}

fn base64_decode(value: &str) -> Result<Vec<u8>, ()> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(value)
        .map_err(|_| ())
}

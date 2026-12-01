// Backend Supabase (PostgREST) — espelha `createSupabaseStore` de lib/store.js.
// Chamadas são bloqueantes (reqwest::blocking) para manter as assinaturas
// síncronas usadas pelo resto do servidor; block_in_place evita travar o worker
// do tokio durante a rede.
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde_json::{Map, Value, json};
use std::time::Duration;
pub const POST_SELECT: &str = "*, post_likes(user_id), post_comments(id, post_id, user_id, body, created_at), post_shares(user_id)";

#[derive(Debug, Clone)]
pub struct StoreError {
    pub code: String,
    pub message: String,
}

impl StoreError {
    pub fn new(code: &str, message: &str) -> Self {
        StoreError {
            code: code.to_string(),
            message: message.to_string(),
        }
    }
}

// Mensagens de diagnóstico do servidor Node (storeErrorHint).
pub fn hint(error: &StoreError) -> Option<String> {
    let has_config = std::env::var("SUPABASE_URL")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
        && std::env::var("SUPABASE_SERVICE_ROLE_KEY")
            .map(|value| !value.is_empty())
            .unwrap_or(false);
    if !has_config {
        return Some("Supabase não configurado. Defina SUPABASE_URL e SUPABASE_SERVICE_ROLE_KEY na Vercel e faça um novo deploy.".to_string());
    }
    let code = error.code.as_str();
    let text = error.message.as_str();
    if code == "42P01" || text.contains("does not exist") && text.contains("relation") {
        return Some("As tabelas ainda não existem no Supabase. Execute o arquivo supabase/schema.sql no SQL Editor do projeto.".to_string());
    }
    if code == "42703"
        || code == "PGRST204"
        || text.contains("does not exist") && text.contains("column")
        || text.contains("could not find the")
    {
        return Some("O banco está com uma versão antiga das tabelas. Execute no SQL Editor do Supabase: supabase/schema.sql, supabase/migration-visit-requests.sql, supabase/migration-booking-checklist.sql e supabase/migration-projects.sql.".to_string());
    }
    if code == "PGRST205" || text.contains("could not find the table") || text.contains("schema cache") {
        return Some("As tabelas não foram encontradas. Execute no SQL Editor do MESMO projeto Supabase: supabase/schema.sql e depois supabase/migration-projects.sql.".to_string());
    }
    if code == "42501" || text.contains("row-level security") {
        return Some("A chave configurada não tem permissão. Use a chave service_role do Supabase (não a chave anon).".to_string());
    }
    if code == "PGRST301" || text.contains("invalid api key") || text.contains("jwt") {
        return Some("SUPABASE_SERVICE_ROLE_KEY inválida. Copie novamente a chave service_role no painel do Supabase.".to_string());
    }
    if code == "PGRST125" || text.contains("invalid path") {
        return Some("SUPABASE_URL inválida. Use apenas https://SEU-PROJETO.supabase.co, sem /rest/v1 no final.".to_string());
    }
    if text.contains("ENOTFOUND") || text.contains("EAI_AGAIN") || text.contains("fetch failed") || text.contains("error sending request") {
        return Some("Não foi possível conectar ao Supabase. Confira a SUPABASE_URL e tente novamente.".to_string());
    }
    None
}

fn enc(value: &str) -> String {
    utf8_percent_encode(value, NON_ALPHANUMERIC).to_string()
}

fn rows(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

fn first(value: Value) -> Option<Value> {
    rows(value).into_iter().next()
}

fn get<'a>(fields: &'a [(&'static str, Value)], key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    fields
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .unwrap_or(&NULL)
}

fn or_null(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::String(s) if s.is_empty() => Value::Null,
        other => other.clone(),
    }
}

pub struct SupabaseStore {
    base: String,
    key: String,
    agent: ureq::Agent,
}

impl SupabaseStore {
    pub fn new(url: &str, key: &str) -> Self {
        let base = format!("{}/rest/v1", url.trim_end_matches('/'));
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .build();
        SupabaseStore {
            base,
            key: key.to_string(),
            agent,
        }
    }

    fn call(
        &self,
        method: &str,
        table: &str,
        query: &str,
        body: Option<&Value>,
    ) -> Result<Value, StoreError> {
        let mut url = format!("{}/{}", self.base, table);
        if !query.is_empty() {
            url.push('?');
            url.push_str(query);
        }
        let key = self.key.clone();
        let agent = &self.agent;
        let body_owned = body.cloned();
        let mut request = agent.request(method, &url);
        request = request
            .set("apikey", &key)
            .set("Authorization", &format!("Bearer {key}"));
        let response = match body_owned.as_ref() {
            Some(body) => request
                .set("Content-Type", "application/json")
                .set("Prefer", "return=representation")
                .send_json(body),
            None => {
                if method != "GET" {
                    request = request.set("Prefer", "return=representation");
                }
                request.call()
            }
        };
        let (status, payload) = match response {
            Ok(response) => (
                response.status() as u16,
                response.into_string().unwrap_or_default(),
            ),
            Err(ureq::Error::Status(code, response)) => {
                (code, response.into_string().unwrap_or_default())
            }
            Err(error) => (0, error.to_string()),
        };
        if status == 0 {
            return Err(StoreError::new("", &payload));
        }
        if !(200..300).contains(&status) {
            let parsed: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
            let code = parsed
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let message = parsed
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or(&payload)
                .to_string();
            return Err(StoreError::new(&code, &message));
        }
        if payload.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&payload)
            .map_err(|error| StoreError::new("", &error.to_string()))
    }

    pub fn ensure_seed(&self) -> Result<(), StoreError> {
        let users = rows(self.call("GET", "users", "select=id&limit=1", None)?);
        if users.is_empty() {
            let body = json!([
                {
                    "name": "Administrador",
                    "username": "admin",
                    "role": "admin",
                    "password_hash": crate::session::hash_password("admin123")
                },
                {
                    "name": "Professor(a)",
                    "username": "professor",
                    "role": "user",
                    "password_hash": crate::session::hash_password("fablab123")
                }
            ]);
            match self.call("POST", "users", "", Some(&body)) {
                Ok(_) => {}
                Err(error) if error.code == "23505" => {}
                Err(error) => return Err(error),
            }
        }
        let machines = rows(self.call("GET", "machines", "select=id&limit=1", None)?);
        if machines.is_empty() {
            let body = json!([
                {"name": "Impressora 3D"},
                {"name": "Cortadora a laser"},
                {"name": "Plotter de recorte"},
                {"name": "Fresadora CNC"},
                {"name": "Scanner 3D"}
            ]);
            match self.call("POST", "machines", "", Some(&body)) {
                Ok(_) => {}
                Err(error) if error.code == "23505" => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    /* ------------------------------- users ------------------------------- */

    pub fn find_user_by_username(&self, username: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("select=*&username=eq.{}", enc(&username.to_lowercase()));
        Ok(first(self.call("GET", "users", &query, None)?.clone())
            .map(|row| user_from_row(&row)))
    }

    pub fn find_user_by_id(&self, id: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("select=*&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "users", &query, None)?).map(|row| user_from_row(&row)))
    }

    pub fn list_users(&self) -> Result<Vec<Value>, StoreError> {
        let data = self.call("GET", "users", "select=*&order=created_at.asc", None)?;
        Ok(rows(data).iter().map(user_from_row).collect())
    }

    pub fn create_user(
        &self,
        name: &str,
        username: &str,
        password_hash: &str,
        role: &str,
        status: &str,
        rm: &str,
        bio: &str,
        github: &str,
    ) -> Result<Value, StoreError> {
        let mut row = Map::new();
        row.insert("name".into(), json!(name));
        row.insert("username".into(), json!(username.to_lowercase()));
        row.insert("role".into(), json!(role));
        row.insert("password_hash".into(), json!(password_hash));
        if status != "active" {
            row.insert("status".into(), json!(status));
        }
        if !rm.is_empty() {
            row.insert("rm".into(), json!(rm));
        }
        if !bio.is_empty() {
            row.insert("bio".into(), json!(bio));
        }
        if !github.is_empty() {
            row.insert("github".into(), json!(github));
        }
        let data = self.call("POST", "users", "select=*", Some(&Value::Object(row)))?;
        first(data)
            .map(|row| user_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn update_user_status(&self, id: &str, status: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("id=eq.{}&select=*", enc(id));
        let data = self.call("PATCH", "users", &query, Some(&json!({ "status": status })))?;
        Ok(first(data).map(|row| user_from_row(&row)))
    }

    pub fn update_user_password(&self, id: &str, password_hash: &str) -> Result<bool, StoreError> {
        let query = format!("id=eq.{}&select=id", enc(id));
        let data = self.call(
            "PATCH",
            "users",
            &query,
            Some(&json!({ "password_hash": password_hash })),
        )?;
        Ok(!rows(data).is_empty())
    }

    pub fn delete_user(&self, id: &str) -> Result<(), StoreError> {
        self.call("DELETE", "users", &format!("id=eq.{}", enc(id)), None)?;
        Ok(())
    }

    /* ------------------------------ machines ----------------------------- */

    pub fn list_machines(&self) -> Result<Vec<Value>, StoreError> {
        let data = self.call("GET", "machines", "select=*&order=created_at.asc", None)?;
        Ok(rows(data).iter().map(machine_from_row).collect())
    }

    pub fn find_machine(&self, id: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("select=*&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "machines", &query, None)?).map(|row| machine_from_row(&row)))
    }

    pub fn create_machine(&self, name: &str) -> Result<Value, StoreError> {
        let data = self.call(
            "POST",
            "machines",
            "select=*",
            Some(&json!({ "name": name })),
        )?;
        first(data)
            .map(|row| machine_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn rename_machine(&self, id: &str, name: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("id=eq.{}&select=*", enc(id));
        let data = self.call("PATCH", "machines", &query, Some(&json!({ "name": name })))?;
        let Some(row) = first(data) else {
            return Ok(None);
        };
        self.call(
            "PATCH",
            "bookings",
            &format!("machine_id=eq.{}", enc(id)),
            Some(&json!({ "machine_name": name })),
        )?;
        Ok(Some(machine_from_row(&row)))
    }

    pub fn delete_machine(&self, id: &str) -> Result<(), StoreError> {
        self.call("DELETE", "machines", &format!("id=eq.{}", enc(id)), None)?;
        Ok(())
    }

    /* ------------------------------ bookings ----------------------------- */

    pub fn list_bookings_by_dates(&self, dates: &[String]) -> Result<Vec<Value>, StoreError> {
        if dates.is_empty() {
            return Ok(Vec::new());
        }
        let list: Vec<String> = dates.iter().map(|date| enc(date)).collect();
        let query = format!(
            "select=*&date=in.({})&order=date.asc,start_time.asc",
            list.join(",")
        );
        Ok(rows(self.call("GET", "bookings", &query, None)?)
            .iter()
            .map(booking_from_row)
            .collect())
    }

    pub fn list_all_bookings(&self) -> Result<Vec<Value>, StoreError> {
        let data = self.call(
            "GET",
            "bookings",
            "select=*&order=date.asc,start_time.asc",
            None,
        )?;
        Ok(rows(data).iter().map(booking_from_row).collect())
    }

    pub fn find_booking(&self, id: &str) -> Result<Option<Value>, StoreError> {
        if !crate::store::is_uuid(id) {
            return Ok(None);
        }
        let query = format!("select=*&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "bookings", &query, None)?).map(|row| booking_from_row(&row)))
    }

    pub fn create_booking(&self, fields: &[(&'static str, Value)]) -> Result<Value, StoreError> {
        let row = json!({
            "user_id": or_null(get(fields, "userId")),
            "user_name": get(fields, "userName"),
            "user_login": get(fields, "userLogin"),
            "date": get(fields, "date"),
            "week_start": get(fields, "weekStart"),
            "day_key": get(fields, "dayKey"),
            "slots": get(fields, "slots"),
            "start_time": get(fields, "start"),
            "end_time": get(fields, "end"),
            "room": get(fields, "room"),
            "students": get(fields, "students"),
            "purpose": get(fields, "purpose"),
            "machine_id": or_null(get(fields, "machineId")),
            "machine_name": or_null(get(fields, "machineName"))
        });
        let data = self.call("POST", "bookings", "select=*", Some(&row))?;
        first(data)
            .map(|row| booking_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn update_booking(
        &self,
        id: &str,
        patch: Map<String, Value>,
    ) -> Result<Option<Value>, StoreError> {
        let row = booking_patch_to_row(&patch);
        let query = format!("id=eq.{}&select=*", enc(id));
        if row.is_empty() {
            let data = self.call("GET", "bookings", &format!("select=*&id=eq.{}", enc(id)), None)?;
            return Ok(first(data).map(|row| booking_from_row(&row)));
        }
        let data = self.call("PATCH", "bookings", &query, Some(&Value::Object(row)))?;
        Ok(first(data).map(|row| booking_from_row(&row)))
    }

    pub fn delete_booking(&self, id: &str) -> Result<(), StoreError> {
        self.call("DELETE", "bookings", &format!("id=eq.{}", enc(id)), None)?;
        Ok(())
    }

    /* ------------------------------- visits ------------------------------ */

    pub fn list_visits_by_user(&self, user_id: &str) -> Result<Vec<Value>, StoreError> {
        let query = format!("select=*&user_id=eq.{}&order=created_at.desc", enc(user_id));
        Ok(rows(self.call("GET", "student_visits", &query, None)?)
            .iter()
            .map(visit_from_row)
            .collect())
    }

    pub fn list_all_visits(&self) -> Result<Vec<Value>, StoreError> {
        let data = self.call(
            "GET",
            "student_visits",
            "select=*&order=created_at.desc",
            None,
        )?;
        Ok(rows(data).iter().map(visit_from_row).collect())
    }

    pub fn find_visit(&self, id: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("select=*&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "student_visits", &query, None)?).map(|row| visit_from_row(&row)))
    }

    pub fn create_visit(&self, fields: &[(&'static str, Value)]) -> Result<Value, StoreError> {
        let row = json!({
            "user_id": get(fields, "userId"),
            "user_name": get(fields, "userName"),
            "user_login": get(fields, "userLogin"),
            "room": get(fields, "room"),
            "purpose": get(fields, "purpose"),
            "students": get(fields, "students"),
            "avg_time": get(fields, "avgTime")
        });
        let data = self.call("POST", "student_visits", "select=*", Some(&row))?;
        first(data)
            .map(|row| visit_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn delete_visit(&self, id: &str) -> Result<(), StoreError> {
        self.call("DELETE", "student_visits", &format!("id=eq.{}", enc(id)), None)?;
        Ok(())
    }

    /* --------------------------- visit requests -------------------------- */

    pub fn create_visit_request(
        &self,
        fields: &[(&'static str, Value)],
    ) -> Result<Value, StoreError> {
        let row = json!({
            "user_id": get(fields, "userId"),
            "user_name": get(fields, "userName"),
            "user_login": get(fields, "userLogin"),
            "room": get(fields, "room"),
            "purpose": get(fields, "purpose"),
            "students": get(fields, "students"),
            "avg_time": get(fields, "avgTime"),
            "status": "pending",
            "seen": false
        });
        let data = self.call("POST", "visit_requests", "select=*", Some(&row))?;
        first(data)
            .map(|row| visit_request_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn list_visit_requests_by_user(&self, user_id: &str) -> Result<Vec<Value>, StoreError> {
        let query = format!("select=*&user_id=eq.{}&order=created_at.desc", enc(user_id));
        Ok(rows(self.call("GET", "visit_requests", &query, None)?)
            .iter()
            .map(visit_request_from_row)
            .collect())
    }

    pub fn list_all_visit_requests(&self) -> Result<Vec<Value>, StoreError> {
        let data = self.call(
            "GET",
            "visit_requests",
            "select=*&order=created_at.desc",
            None,
        )?;
        Ok(rows(data).iter().map(visit_request_from_row).collect())
    }

    pub fn find_visit_request(&self, id: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("select=*&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "visit_requests", &query, None)?)
            .map(|row| visit_request_from_row(&row)))
    }

    pub fn decide_visit_request(
        &self,
        id: &str,
        status: &str,
    ) -> Result<Option<Value>, StoreError> {
        let query = format!("id=eq.{}&status=eq.pending&select=*", enc(id));
        let data = self.call(
            "PATCH",
            "visit_requests",
            &query,
            Some(&json!({ "status": status, "decided_at": crate::dates::now_iso() })),
        )?;
        Ok(first(data).map(|row| visit_request_from_row(&row)))
    }

    pub fn mark_visit_request_seen(&self, id: &str) -> Result<Option<Value>, StoreError> {
        let query = format!("id=eq.{}&select=*", enc(id));
        let data = self.call(
            "PATCH",
            "visit_requests",
            &query,
            Some(&json!({ "seen": true })),
        )?;
        Ok(first(data).map(|row| visit_request_from_row(&row)))
    }

    /* -------------------------------- posts ------------------------------ */

    pub fn list_posts(&self, status: Option<&str>) -> Result<Vec<Value>, StoreError> {
        let mut query = format!("select={POST_SELECT}");
        if let Some(status) = status {
            query.push_str(&format!("&status=eq.{}", enc(status)));
        }
        query.push_str("&order=created_at.desc");
        let data = self.call("GET", "posts", &query, None)?;
        Ok(rows(data).iter().map(post_from_row).collect())
    }

    pub fn find_post(&self, id: &str) -> Result<Option<Value>, StoreError> {
        if !crate::store::is_uuid(id) {
            return Ok(None);
        }
        let query = format!("select={POST_SELECT}&id=eq.{}", enc(id));
        Ok(first(self.call("GET", "posts", &query, None)?).map(|row| post_from_row(&row)))
    }

    pub fn create_post(
        &self,
        author_id: &str,
        title: &str,
        body: &str,
        image_url: &str,
        images: &[Value],
        status: &str,
    ) -> Result<Value, StoreError> {
        let first_image = images
            .first()
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .unwrap_or(image_url);
        let row = json!({
            "author_id": author_id,
            "title": title,
            "body": body,
            "image_url": first_image,
            "image_urls": images,
            "status": status
        });
        let data = self.call("POST", "posts", &format!("select={POST_SELECT}"), Some(&row))?;
        first(data)
            .map(|row| post_from_row(&row))
            .ok_or_else(|| StoreError::new("", "insert sem resposta"))
    }

    pub fn update_post(
        &self,
        id: &str,
        patch: Map<String, Value>,
    ) -> Result<Option<Value>, StoreError> {
        let mut row = Map::new();
        if let Some(status) = patch.get("status") {
            row.insert("status".into(), status.clone());
        }
        if let Some(images) = patch.get("images") {
            row.insert("image_urls".into(), images.clone());
        }
        if let Some(image) = patch.get("imageUrl") {
            row.insert("image_url".into(), image.clone());
        }
        if let Some(coauthor) = patch.get("coauthorId") {
            row.insert("coauthor_id".into(), or_null(coauthor));
        }
        if row.is_empty() {
            return self.find_post(id);
        }
        let query = format!("id=eq.{}&select={POST_SELECT}", enc(id));
        let data = self.call("PATCH", "posts", &query, Some(&Value::Object(row)))?;
        Ok(first(data).map(|row| post_from_row(&row)))
    }

    pub fn delete_post(&self, id: &str) -> Result<(), StoreError> {
        self.call("DELETE", "posts", &format!("id=eq.{}", enc(id)), None)?;
        Ok(())
    }

    pub fn toggle_like(&self, post_id: &str, user_id: &str) -> Result<Option<Value>, StoreError> {
        let Some(post) = self.find_post(post_id)? else {
            return Ok(None);
        };
        let likes = post
            .get("likes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let liked = likes.iter().any(|value| value.as_str() == Some(user_id));
        if liked {
            self.call(
                "DELETE",
                "post_likes",
                &format!(
                    "post_id=eq.{}&user_id=eq.{}",
                    enc(post_id),
                    enc(user_id)
                ),
                None,
            )?;
        } else {
            self.call(
                "POST",
                "post_likes",
                "",
                Some(&json!({ "post_id": post_id, "user_id": user_id })),
            )?;
        }
        let count = if liked {
            likes.len().saturating_sub(1)
        } else {
            likes.len() + 1
        };
        Ok(Some(json!({ "liked": !liked, "count": count })))
    }

    pub fn add_share(&self, post_id: &str, user_id: &str) -> Result<Option<Value>, StoreError> {
        let Some(post) = self.find_post(post_id)? else {
            return Ok(None);
        };
        self.call(
            "POST",
            "post_shares",
            "",
            Some(&json!({ "post_id": post_id, "user_id": user_id })),
        )?;
        let count = post
            .get("shares")
            .and_then(Value::as_array)
            .map(|shares| shares.len())
            .unwrap_or(0);
        Ok(Some(json!({ "count": count + 1 })))
    }

    pub fn create_comment(
        &self,
        post_id: &str,
        user_id: &str,
        body: &str,
    ) -> Result<Option<Value>, StoreError> {
        let data = self.call(
            "POST",
            "post_comments",
            "select=*",
            Some(&json!({ "post_id": post_id, "user_id": user_id, "body": body })),
        )?;
        Ok(first(data).map(|row| {
            json!({
                "id": row.get("id"),
                "postId": row.get("post_id"),
                "userId": row.get("user_id"),
                "body": row.get("body"),
                "createdAt": row.get("created_at")
            })
        }))
    }
}

/* ------------------------- snake_case -> camelCase ------------------------ */

fn opt_text(value: Option<&Value>) -> Value {
    match value {
        Some(Value::String(s)) => json!(s),
        _ => Value::Null,
    }
}

fn str_or(value: Option<&Value>, fallback: &str) -> String {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn user_from_row(row: &Value) -> Value {
    json!({
        "id": row.get("id"),
        "name": row.get("name"),
        "username": row.get("username"),
        "role": row.get("role"),
        "status": str_or(row.get("status"), "active"),
        "rm": str_or(row.get("rm"), ""),
        "bio": str_or(row.get("bio"), ""),
        "github": str_or(row.get("github"), ""),
        "passwordHash": row.get("password_hash"),
        "createdAt": row.get("created_at")
    })
}

fn machine_from_row(row: &Value) -> Value {
    json!({
        "id": row.get("id"),
        "name": row.get("name"),
        "createdAt": row.get("created_at")
    })
}

fn booking_from_row(row: &Value) -> Value {
    json!({
        "id": row.get("id"),
        "userId": row.get("user_id"),
        "userName": row.get("user_name"),
        "userLogin": row.get("user_login"),
        "date": row.get("date"),
        "weekStart": row.get("week_start"),
        "dayKey": row.get("day_key"),
        "slots": match row.get("slots") { Some(Value::Array(items)) => json!(items), _ => json!([]) },
        "start": row.get("start_time"),
        "end": row.get("end_time"),
        "room": row.get("room"),
        "students": row.get("students"),
        "purpose": row.get("purpose"),
        "machineId": row.get("machine_id"),
        "machineName": row.get("machine_name"),
        "doneAt": opt_text(row.get("done_at")),
        "createdAt": row.get("created_at")
    })
}

fn visit_from_row(row: &Value) -> Value {
    json!({
        "id": row.get("id"),
        "userId": row.get("user_id"),
        "userName": row.get("user_name"),
        "userLogin": row.get("user_login"),
        "room": row.get("room"),
        "purpose": row.get("purpose"),
        "students": row.get("students"),
        "avgTime": row.get("avg_time"),
        "createdAt": row.get("created_at")
    })
}

fn visit_request_from_row(row: &Value) -> Value {
    json!({
        "id": row.get("id"),
        "userId": row.get("user_id"),
        "userName": row.get("user_name"),
        "userLogin": row.get("user_login"),
        "room": row.get("room"),
        "purpose": row.get("purpose"),
        "students": row.get("students"),
        "avgTime": row.get("avg_time"),
        "status": str_or(row.get("status"), "pending"),
        "seen": row.get("seen").and_then(Value::as_bool).unwrap_or(false),
        "createdAt": row.get("created_at"),
        "decidedAt": opt_text(row.get("decided_at"))
    })
}

fn post_from_row(row: &Value) -> Value {
    let image_url = str_or(row.get("image_url"), "");
    let mut images: Vec<Value> = row
        .get("image_urls")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter(|value| value.as_str().is_some_and(|text| !text.is_empty()))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if images.is_empty() && !image_url.is_empty() {
        images.push(json!(image_url));
    }
    let likes: Vec<Value> = row
        .get("post_likes")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|item| item.get("user_id").cloned().unwrap_or(Value::Null)).collect())
        .unwrap_or_default();
    let shares: Vec<Value> = row
        .get("post_shares")
        .and_then(Value::as_array)
        .map(|list| list.iter().map(|item| item.get("user_id").cloned().unwrap_or(Value::Null)).collect())
        .unwrap_or_default();
    let mut comments: Vec<Value> = row
        .get("post_comments")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|comment| {
                    json!({
                        "id": comment.get("id"),
                        "postId": comment.get("post_id"),
                        "userId": comment.get("user_id"),
                        "body": comment.get("body"),
                        "createdAt": comment.get("created_at")
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    comments.sort_by(|a, b| {
        a.get("createdAt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .cmp(b.get("createdAt").and_then(Value::as_str).unwrap_or(""))
    });
    let first_image = images
        .first()
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| image_url.clone());
    json!({
        "id": row.get("id"),
        "authorId": row.get("author_id"),
        "coauthorId": opt_text(row.get("coauthor_id")),
        "title": row.get("title"),
        "body": str_or(row.get("body"), ""),
        "imageUrl": first_image,
        "images": images,
        "status": row.get("status"),
        "likes": likes,
        "shares": shares,
        "comments": comments,
        "createdAt": row.get("created_at"),
        "updatedAt": row.get("updated_at")
    })
}

fn booking_patch_to_row(patch: &Map<String, Value>) -> Map<String, Value> {
    let mut row = Map::new();
    for (key, column) in [
        ("userName", "user_name"),
        ("userLogin", "user_login"),
        ("date", "date"),
        ("weekStart", "week_start"),
        ("dayKey", "day_key"),
        ("slots", "slots"),
        ("start", "start_time"),
        ("end", "end_time"),
        ("room", "room"),
        ("students", "students"),
        ("purpose", "purpose"),
    ] {
        if let Some(value) = patch.get(key) {
            row.insert(column.into(), value.clone());
        }
    }
    for (key, column) in [
        ("userId", "user_id"),
        ("machineId", "machine_id"),
        ("machineName", "machine_name"),
        ("doneAt", "done_at"),
    ] {
        if let Some(value) = patch.get(key) {
            row.insert(column.into(), or_null(value));
        }
    }
    row
}

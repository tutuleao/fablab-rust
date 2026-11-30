use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn text(value: &Value) -> String {
    value.as_str().unwrap_or("").to_string()
}

fn field<'a>(value: &'a Value, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    value.get(key).unwrap_or(&NULL)
}

fn truthy_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Bool(false) => String::new(),
        Value::Number(n) if n.as_f64() == Some(0.0) => String::new(),
        other => other.to_string(),
    }
}

fn created() -> String {
    crate::dates::now_iso()
}

fn seed() -> Value {
    json!({
        "users": [
            {
                "name": "Administrador",
                "username": "admin",
                "role": "admin",
                "passwordHash": crate::session::hash_password("admin123")
            },
            {
                "name": "Professor(a)",
                "username": "professor",
                "role": "user",
                "passwordHash": crate::session::hash_password("fablab123")
            }
        ],
        "machines": [
            { "name": "Impressora 3D" },
            { "name": "Cortadora a laser" },
            { "name": "Plotter de recorte" },
            { "name": "Fresadora CNC" },
            { "name": "Scanner 3D" }
        ]
    })
}

fn normalize(db: &mut Value) {
    if !db.is_object() {
        *db = json!({});
    }
    let seed_needed = match db.get("users").and_then(Value::as_array) {
        Some(users) => users.is_empty(),
        None => true,
    };
    if seed_needed {
        let seed = seed();
        let now = created();
        let users: Vec<Value> = seed["users"]
            .as_array()
            .unwrap()
            .iter()
            .map(|user| {
                let mut record = user.as_object().unwrap().clone();
                record.insert("id".into(), json!(uuid::Uuid::new_v4().to_string()));
                record.insert("createdAt".into(), json!(now));
                Value::Object(record)
            })
            .collect();
        db["users"] = Value::Array(users);
        let machines_empty = match db.get("machines").and_then(Value::as_array) {
            Some(list) => list.is_empty(),
            None => true,
        };
        if machines_empty {
            let now = created();
            let machines: Vec<Value> = seed["machines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|machine| {
                    json!({
                        "id": uuid::Uuid::new_v4().to_string(),
                        "name": machine["name"],
                        "createdAt": now
                    })
                })
                .collect();
            db["machines"] = Value::Array(machines);
        }
    }
    for key in [
        "machines",
        "bookings",
        "studentVisits",
        "visitRequests",
        "posts",
        "postLikes",
        "postComments",
        "postShares",
    ] {
        if !db.get(key).is_some_and(Value::is_array) {
            db[key] = json!([]);
        }
    }
    if let Some(users) = db.get_mut("users").and_then(Value::as_array_mut) {
        for user in users {
            if let Some(object) = user.as_object_mut() {
                for (key, empty) in [
                    ("status", "active"),
                    ("rm", ""),
                    ("bio", ""),
                    ("github", ""),
                ] {
                    let missing = match object.get(key) {
                        None => true,
                        Some(Value::Null) => true,
                        Some(Value::String(s)) => key == "status" && s.is_empty(),
                        _ => false,
                    };
                    if missing {
                        object.insert(key.to_string(), json!(empty));
                    }
                }
            }
        }
    }
}

pub struct Store {
    pub db: Value,
    path: PathBuf,
}

impl Store {
    pub fn load() -> Self {
        let dir = match std::env::var("FABLAB_DATA_DIR") {
            Ok(value) if !value.is_empty() => PathBuf::from(value),
            _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        };
        let path = dir.join("db.json");
        let mut db = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .unwrap_or_else(|| json!({}));
        normalize(&mut db);
        let store = Store { db, path };
        store.save();
        store
    }

    fn save(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let temp = self.path.with_extension("json.tmp");
        if let Ok(raw) = serde_json::to_string_pretty(&self.db) {
            if fs::write(&temp, raw).is_ok() && fs::rename(&temp, &self.path).is_err() {
                let _ = fs::copy(&temp, &self.path);
                let _ = fs::remove_file(&temp);
            }
        }
    }

    fn array(&self, key: &str) -> Vec<Value> {
        self.db
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }

    fn push(&mut self, key: &str, record: Value) {
        if let Some(list) = self.db.get_mut(key).and_then(Value::as_array_mut) {
            list.push(record);
        }
    }

    pub fn find_user_by_username(&self, username: &str) -> Option<Value> {
        self.array("users").into_iter().find(|user| {
            user.get("username")
                .and_then(Value::as_str)
                .is_some_and(|value| value.eq_ignore_ascii_case(username))
        })
    }

    pub fn find_user_by_id(&self, id: &str) -> Option<Value> {
        self.array("users")
            .into_iter()
            .find(|user| user.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn list_users(&self) -> Vec<Value> {
        self.array("users")
    }

    pub fn create_user(
        &mut self,
        name: &str,
        username: &str,
        password_hash: &str,
        role: &str,
        status: &str,
        rm: &str,
        bio: &str,
        github: &str,
    ) -> Result<Value, ()> {
        let login = username.to_lowercase();
        if self.array("users").iter().any(|user| {
            user.get("username")
                .and_then(Value::as_str)
                .is_some_and(|value| value.to_lowercase() == login)
        }) {
            return Err(());
        }
        let record = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "name": name,
            "username": login,
            "role": role,
            "status": status,
            "rm": rm,
            "bio": bio,
            "github": github,
            "passwordHash": password_hash,
            "createdAt": created()
        });
        self.push("users", record.clone());
        self.save();
        Ok(record)
    }

    pub fn update_user_status(&mut self, id: &str, status: &str) -> Option<Value> {
        let users = self.db.get_mut("users")?.as_array_mut()?;
        let user = users
            .iter_mut()
            .find(|user| user.get("id").and_then(Value::as_str) == Some(id))?;
        user["status"] = json!(status);
        let result = user.clone();
        self.save();
        Some(result)
    }

    pub fn update_user_password(&mut self, id: &str, password_hash: &str) -> bool {
        let Some(users) = self.db.get_mut("users").and_then(Value::as_array_mut) else {
            return false;
        };
        let Some(user) = users
            .iter_mut()
            .find(|user| user.get("id").and_then(Value::as_str) == Some(id))
        else {
            return false;
        };
        user["passwordHash"] = json!(password_hash);
        self.save();
        true
    }

    pub fn delete_user(&mut self, id: &str) {
        if let Some(users) = self.db.get_mut("users").and_then(Value::as_array_mut) {
            users.retain(|user| user.get("id").and_then(Value::as_str) != Some(id));
        }
        self.save();
    }

    pub fn list_machines(&self) -> Vec<Value> {
        self.array("machines")
    }

    pub fn find_machine(&self, id: &str) -> Option<Value> {
        self.array("machines")
            .into_iter()
            .find(|machine| machine.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn create_machine(&mut self, name: &str) -> Result<Value, ()> {
        if self
            .array("machines")
            .iter()
            .any(|machine| machine_name(machine).eq_ignore_ascii_case(name))
        {
            return Err(());
        }
        let record = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "name": name,
            "createdAt": created()
        });
        self.push("machines", record.clone());
        self.save();
        Ok(record)
    }

    pub fn rename_machine(&mut self, id: &str, name: &str) -> Result<Option<Value>, ()> {
        if self.array("machines").iter().any(|machine| {
            machine.get("id").and_then(Value::as_str) != Some(id)
                && machine_name(machine).eq_ignore_ascii_case(name)
        }) {
            return Err(());
        }
        let Some(machines) = self.db.get_mut("machines").and_then(Value::as_array_mut) else {
            return Ok(None);
        };
        let Some(machine) = machines
            .iter_mut()
            .find(|machine| machine.get("id").and_then(Value::as_str) == Some(id))
        else {
            return Ok(None);
        };
        machine["name"] = json!(name);
        let result = machine.clone();
        if let Some(bookings) = self.db.get_mut("bookings").and_then(Value::as_array_mut) {
            for booking in bookings {
                if booking.get("machineId").and_then(Value::as_str) == Some(id) {
                    booking["machineName"] = json!(name);
                }
            }
        }
        self.save();
        Ok(Some(result))
    }

    pub fn delete_machine(&mut self, id: &str) {
        if let Some(machines) = self.db.get_mut("machines").and_then(Value::as_array_mut) {
            machines.retain(|machine| machine.get("id").and_then(Value::as_str) != Some(id));
        }
        self.save();
    }

    pub fn list_bookings_by_dates(&self, dates: &[String]) -> Vec<Value> {
        self.array("bookings")
            .into_iter()
            .filter(|booking| {
                booking
                    .get("date")
                    .and_then(Value::as_str)
                    .is_some_and(|date| dates.iter().any(|item| item == date))
            })
            .collect()
    }

    pub fn list_all_bookings(&self) -> Vec<Value> {
        self.array("bookings")
    }

    pub fn find_booking(&self, id: &str) -> Option<Value> {
        self.array("bookings")
            .into_iter()
            .find(|booking| booking.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn create_booking(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        let mut record = Map::new();
        for (key, value) in fields {
            record.insert(key.to_string(), value);
        }
        record.insert("id".into(), json!(uuid::Uuid::new_v4().to_string()));
        record.insert("doneAt".into(), Value::Null);
        record.insert("createdAt".into(), json!(created()));
        let record = Value::Object(record);
        self.push("bookings", record.clone());
        self.save();
        record
    }

    pub fn update_booking(&mut self, id: &str, patch: Map<String, Value>) -> Option<Value> {
        let bookings = self.db.get_mut("bookings")?.as_array_mut()?;
        let booking = bookings
            .iter_mut()
            .find(|booking| booking.get("id").and_then(Value::as_str) == Some(id))?;
        if let Some(object) = booking.as_object_mut() {
            for (key, value) in patch {
                object.insert(key, value);
            }
        }
        let result = booking.clone();
        self.save();
        Some(result)
    }

    pub fn delete_booking(&mut self, id: &str) {
        if let Some(bookings) = self.db.get_mut("bookings").and_then(Value::as_array_mut) {
            bookings.retain(|booking| booking.get("id").and_then(Value::as_str) != Some(id));
        }
        self.save();
    }

    pub fn list_visits_by_user(&self, user_id: &str) -> Vec<Value> {
        self.array("studentVisits")
            .into_iter()
            .filter(|visit| visit.get("userId").and_then(Value::as_str) == Some(user_id))
            .collect()
    }

    pub fn list_all_visits(&self) -> Vec<Value> {
        self.array("studentVisits")
    }

    pub fn find_visit(&self, id: &str) -> Option<Value> {
        self.array("studentVisits")
            .into_iter()
            .find(|visit| visit.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn create_visit(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        let mut record = Map::new();
        for (key, value) in fields {
            record.insert(key.to_string(), value);
        }
        record.insert("id".into(), json!(uuid::Uuid::new_v4().to_string()));
        record.insert("createdAt".into(), json!(created()));
        let record = Value::Object(record);
        self.push("studentVisits", record.clone());
        self.save();
        record
    }

    pub fn delete_visit(&mut self, id: &str) {
        if let Some(visits) = self.db.get_mut("studentVisits").and_then(Value::as_array_mut) {
            visits.retain(|visit| visit.get("id").and_then(Value::as_str) != Some(id));
        }
        self.save();
    }

    pub fn create_visit_request(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        let mut record = Map::new();
        for (key, value) in fields {
            record.insert(key.to_string(), value);
        }
        record.insert("id".into(), json!(uuid::Uuid::new_v4().to_string()));
        record.insert("status".into(), json!("pending"));
        record.insert("seen".into(), json!(false));
        record.insert("createdAt".into(), json!(created()));
        record.insert("decidedAt".into(), Value::Null);
        let record = Value::Object(record);
        self.push("visitRequests", record.clone());
        self.save();
        record
    }

    pub fn list_visit_requests_by_user(&self, user_id: &str) -> Vec<Value> {
        self.array("visitRequests")
            .into_iter()
            .filter(|request| request.get("userId").and_then(Value::as_str) == Some(user_id))
            .collect()
    }

    pub fn list_all_visit_requests(&self) -> Vec<Value> {
        self.array("visitRequests")
    }

    pub fn find_visit_request(&self, id: &str) -> Option<Value> {
        self.array("visitRequests")
            .into_iter()
            .find(|request| request.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn decide_visit_request(&mut self, id: &str, status: &str) -> Option<Value> {
        let requests = self.db.get_mut("visitRequests")?.as_array_mut()?;
        let index = requests
            .iter()
            .position(|request| request.get("id").and_then(Value::as_str) == Some(id))?;
        if requests[index].get("status").and_then(Value::as_str) == Some("pending") {
            requests[index]["status"] = json!(status);
            requests[index]["decidedAt"] = json!(created());
            let result = requests[index].clone();
            self.save();
            Some(result)
        } else {
            Some(requests[index].clone())
        }
    }

    pub fn mark_visit_request_seen(&mut self, id: &str) -> Option<Value> {
        let requests = self.db.get_mut("visitRequests")?.as_array_mut()?;
        let request = requests
            .iter_mut()
            .find(|request| request.get("id").and_then(Value::as_str) == Some(id))?;
        request["seen"] = json!(true);
        let result = request.clone();
        self.save();
        Some(result)
    }

    pub fn list_posts(&self, status: Option<&str>) -> Vec<Value> {
        let mut posts: Vec<Value> = self
            .array("posts")
            .into_iter()
            .filter(|post| match status {
                None => true,
                Some(value) => post.get("status").and_then(Value::as_str) == Some(value),
            })
            .collect();
        posts.sort_by(|a, b| {
            text(field(b, "createdAt")).cmp(&text(field(a, "createdAt")))
        });
        posts
    }

    pub fn find_post(&self, id: &str) -> Option<Value> {
        self.array("posts")
            .into_iter()
            .find(|post| post.get("id").and_then(Value::as_str) == Some(id))
    }

    pub fn create_post(
        &mut self,
        author_id: &str,
        title: &str,
        body: &str,
        image_url: &str,
        images: &[Value],
        status: &str,
    ) -> Value {
        let now = created();
        let record = json!({
            "authorId": author_id,
            "title": title,
            "body": body,
            "imageUrl": image_url,
            "images": images,
            "status": status,
            "id": uuid::Uuid::new_v4().to_string(),
            "coauthorId": Value::Null,
            "likes": [],
            "shares": [],
            "comments": [],
            "createdAt": now,
            "updatedAt": now
        });
        self.push("posts", record.clone());
        self.save();
        record
    }

    pub fn update_post(&mut self, id: &str, patch: Map<String, Value>) -> Option<Value> {
        let posts = self.db.get_mut("posts")?.as_array_mut()?;
        let post = posts
            .iter_mut()
            .find(|post| post.get("id").and_then(Value::as_str) == Some(id))?;
        if let Some(object) = post.as_object_mut() {
            for (key, value) in patch {
                object.insert(key, value);
            }
            object.insert("updatedAt".into(), json!(created()));
        }
        let result = post.clone();
        self.save();
        Some(result)
    }

    pub fn delete_post(&mut self, id: &str) {
        if let Some(posts) = self.db.get_mut("posts").and_then(Value::as_array_mut) {
            posts.retain(|post| post.get("id").and_then(Value::as_str) != Some(id));
        }
        for key in ["postLikes", "postComments", "postShares"] {
            if let Some(list) = self.db.get_mut(key).and_then(Value::as_array_mut) {
                list.retain(|item| item.get("postId").and_then(Value::as_str) != Some(id));
            }
        }
        self.save();
    }

    pub fn toggle_like(&mut self, post_id: &str, user_id: &str) -> Option<Value> {
        let posts = self.db.get_mut("posts")?.as_array_mut()?;
        let post = posts
            .iter_mut()
            .find(|post| post.get("id").and_then(Value::as_str) == Some(post_id))?;
        let likes = post.get_mut("likes")?.as_array_mut()?;
        let liked = likes
            .iter()
            .any(|value| value.as_str() == Some(user_id));
        if liked {
            likes.retain(|value| value.as_str() != Some(user_id));
        } else {
            likes.push(json!(user_id));
        }
        let count = likes.len();
        self.save();
        Some(json!({ "liked": !liked, "count": count }))
    }

    pub fn add_share(&mut self, post_id: &str, user_id: &str) -> Option<Value> {
        let posts = self.db.get_mut("posts")?.as_array_mut()?;
        let post = posts
            .iter_mut()
            .find(|post| post.get("id").and_then(Value::as_str) == Some(post_id))?;
        let shares = post.get_mut("shares")?.as_array_mut()?;
        shares.push(json!(user_id));
        let count = shares.len();
        self.save();
        Some(json!({ "count": count }))
    }

    pub fn create_comment(&mut self, post_id: &str, user_id: &str, body: &str) -> Option<Value> {
        let comment = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "postId": post_id,
            "userId": user_id,
            "body": body,
            "createdAt": created()
        });
        let posts = self.db.get_mut("posts")?.as_array_mut()?;
        let post = posts
            .iter_mut()
            .find(|post| post.get("id").and_then(Value::as_str) == Some(post_id))?;
        post.get_mut("comments")?.as_array_mut()?.push(comment.clone());
        self.save();
        Some(comment)
    }
}

fn machine_name(machine: &Value) -> String {
    machine
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

pub fn public_user(user: &Value) -> Value {
    json!({
        "id": field(user, "id"),
        "name": field(user, "name"),
        "username": field(user, "username"),
        "role": field(user, "role"),
        "status": if truthy_string(field(user, "status")).is_empty() { "active".to_string() } else { truthy_string(field(user, "status")) },
        "rm": truthy_string(field(user, "rm")),
        "bio": truthy_string(field(user, "bio")),
        "github": truthy_string(field(user, "github"))
    })
}

pub fn user_profile(user: Option<&Value>) -> Value {
    let Some(user) = user else {
        return Value::Null;
    };
    let role = text(field(user, "role"));
    json!({
        "id": field(user, "id"),
        "name": field(user, "name"),
        "username": field(user, "username"),
        "role": field(user, "role"),
        "teacher": role == "user",
        "student": role == "student",
        "github": truthy_string(field(user, "github"))
    })
}

pub fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        match index {
            8 | 13 | 18 | 23 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

/* -------------------------------------------------------------------------- */
/* Backend: escolhe local (JSON) ou Supabase, como createStore() do Node      */
/* -------------------------------------------------------------------------- */

use crate::supabase::{StoreError, SupabaseStore};

pub enum BackendKind {
    Local(Store),
    Supabase(SupabaseStore),
}

pub struct Backend {
    kind: BackendKind,
    error: Option<StoreError>,
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

impl Backend {
    pub fn load() -> Self {
        let url = env_value("SUPABASE_URL");
        let key = env_value("SUPABASE_SERVICE_ROLE_KEY");
        if let (Some(url), Some(key)) = (url, key) {
            let supabase = SupabaseStore::new(&url, &key);
            if let Err(error) = supabase.ensure_seed() {
                eprintln!("Erro ao preparar o Supabase: {}", error.message);
                std::process::exit(1);
            }
            return Backend {
                kind: BackendKind::Supabase(supabase),
                error: None,
            };
        }
        Backend {
            kind: BackendKind::Local(Store::load()),
            error: None,
        }
    }

    pub fn mode(&self) -> &'static str {
        match self.kind {
            BackendKind::Local(_) => "local",
            BackendKind::Supabase(_) => "supabase",
        }
    }

    // Erro do store vira 500 no fim da requisição, como o try/catch do Node.
    pub fn take_error(&mut self) -> Option<StoreError> {
        self.error.take()
    }

    fn failed(&self) -> bool {
        self.error.is_some()
    }

    fn record<T>(&mut self, result: Result<T, StoreError>, default: T) -> T {
        match result {
            Ok(value) => value,
            Err(error) => {
                if self.error.is_none() {
                    self.error = Some(error);
                }
                default
            }
        }
    }

    fn record_conflict(&mut self, result: Result<Value, StoreError>) -> Result<Value, ()> {
        match result {
            Ok(value) => Ok(value),
            Err(error) if error.code == "23505" => Err(()),
            Err(error) => {
                if self.error.is_none() {
                    self.error = Some(error);
                }
                Err(())
            }
        }
    }

    pub fn find_user_by_username(&mut self, username: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_user_by_username(username)),
            BackendKind::Supabase(store) => store.find_user_by_username(username),
        };
        self.record(result, None)
    }

    pub fn find_user_by_id(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_user_by_id(id)),
            BackendKind::Supabase(store) => store.find_user_by_id(id),
        };
        self.record(result, None)
    }

    pub fn list_users(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_users()),
            BackendKind::Supabase(store) => store.list_users(),
        };
        self.record(result, Vec::new())
    }

    pub fn create_user(
        &mut self,
        name: &str,
        username: &str,
        password_hash: &str,
        role: &str,
        status: &str,
        rm: &str,
        bio: &str,
        github: &str,
    ) -> Result<Value, ()> {
        if self.failed() {
            return Err(());
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => store
                .create_user(name, username, password_hash, role, status, rm, bio, github)
                .map_err(|_| StoreError::new("23505", "duplicado")),
            BackendKind::Supabase(store) => {
                store.create_user(name, username, password_hash, role, status, rm, bio, github)
            }
        };
        self.record_conflict(result)
    }

    pub fn update_user_status(&mut self, id: &str, status: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.update_user_status(id, status)),
            BackendKind::Supabase(store) => store.update_user_status(id, status),
        };
        self.record(result, None)
    }

    pub fn update_user_password(&mut self, id: &str, password_hash: &str) -> bool {
        if self.failed() {
            return false;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.update_user_password(id, password_hash)),
            BackendKind::Supabase(store) => store.update_user_password(id, password_hash),
        };
        self.record(result, false)
    }

    pub fn delete_user(&mut self, id: &str) {
        if self.failed() {
            return;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                store.delete_user(id);
                Ok(())
            }
            BackendKind::Supabase(store) => store.delete_user(id),
        };
        let _: () = self.record(result, ());
    }

    pub fn list_machines(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_machines()),
            BackendKind::Supabase(store) => store.list_machines(),
        };
        self.record(result, Vec::new())
    }

    pub fn find_machine(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_machine(id)),
            BackendKind::Supabase(store) => store.find_machine(id),
        };
        self.record(result, None)
    }

    pub fn create_machine(&mut self, name: &str) -> Result<Value, ()> {
        if self.failed() {
            return Err(());
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => store
                .create_machine(name)
                .map_err(|_| StoreError::new("23505", "duplicado")),
            BackendKind::Supabase(store) => store.create_machine(name),
        };
        self.record_conflict(result)
    }

    pub fn rename_machine(&mut self, id: &str, name: &str) -> Result<Option<Value>, ()> {
        if self.failed() {
            return Err(());
        }
        match &mut self.kind {
            BackendKind::Local(store) => match store.rename_machine(id, name) {
                Ok(value) => Ok(value),
                Err(()) => Err(()),
            },
            BackendKind::Supabase(store) => match store.rename_machine(id, name) {
                Ok(value) => Ok(value),
                Err(error) if error.code == "23505" => Err(()),
                Err(error) => {
                    if self.error.is_none() {
                        self.error = Some(error);
                    }
                    Ok(None)
                }
            },
        }
    }

    pub fn delete_machine(&mut self, id: &str) {
        if self.failed() {
            return;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                store.delete_machine(id);
                Ok(())
            }
            BackendKind::Supabase(store) => store.delete_machine(id),
        };
        let _: () = self.record(result, ());
    }

    pub fn list_bookings_by_dates(&mut self, dates: &[String]) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_bookings_by_dates(dates)),
            BackendKind::Supabase(store) => store.list_bookings_by_dates(dates),
        };
        self.record(result, Vec::new())
    }

    pub fn list_all_bookings(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_all_bookings()),
            BackendKind::Supabase(store) => store.list_all_bookings(),
        };
        self.record(result, Vec::new())
    }

    pub fn find_booking(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_booking(id)),
            BackendKind::Supabase(store) => store.find_booking(id),
        };
        self.record(result, None)
    }

    pub fn create_booking(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        if self.failed() {
            return Value::Null;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.create_booking(fields)),
            BackendKind::Supabase(store) => store.create_booking(&fields),
        };
        self.record(result, Value::Null)
    }

    pub fn update_booking(&mut self, id: &str, patch: Map<String, Value>) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.update_booking(id, patch)),
            BackendKind::Supabase(store) => store.update_booking(id, patch),
        };
        self.record(result, None)
    }

    pub fn delete_booking(&mut self, id: &str) {
        if self.failed() {
            return;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                store.delete_booking(id);
                Ok(())
            }
            BackendKind::Supabase(store) => store.delete_booking(id),
        };
        let _: () = self.record(result, ());
    }

    pub fn list_visits_by_user(&mut self, user_id: &str) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_visits_by_user(user_id)),
            BackendKind::Supabase(store) => store.list_visits_by_user(user_id),
        };
        self.record(result, Vec::new())
    }

    pub fn list_all_visits(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_all_visits()),
            BackendKind::Supabase(store) => store.list_all_visits(),
        };
        self.record(result, Vec::new())
    }

    pub fn find_visit(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_visit(id)),
            BackendKind::Supabase(store) => store.find_visit(id),
        };
        self.record(result, None)
    }

    pub fn create_visit(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        if self.failed() {
            return Value::Null;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.create_visit(fields)),
            BackendKind::Supabase(store) => store.create_visit(&fields),
        };
        self.record(result, Value::Null)
    }

    pub fn delete_visit(&mut self, id: &str) {
        if self.failed() {
            return;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                store.delete_visit(id);
                Ok(())
            }
            BackendKind::Supabase(store) => store.delete_visit(id),
        };
        let _: () = self.record(result, ());
    }

    pub fn create_visit_request(&mut self, fields: Vec<(&'static str, Value)>) -> Value {
        if self.failed() {
            return Value::Null;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.create_visit_request(fields)),
            BackendKind::Supabase(store) => store.create_visit_request(&fields),
        };
        self.record(result, Value::Null)
    }

    pub fn list_visit_requests_by_user(&mut self, user_id: &str) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_visit_requests_by_user(user_id)),
            BackendKind::Supabase(store) => store.list_visit_requests_by_user(user_id),
        };
        self.record(result, Vec::new())
    }

    pub fn list_all_visit_requests(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_all_visit_requests()),
            BackendKind::Supabase(store) => store.list_all_visit_requests(),
        };
        self.record(result, Vec::new())
    }

    // A tabela pode não existir logo após um deploy; o aviso do admin funciona.
    pub fn list_all_visit_requests_safely(&mut self) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        match &mut self.kind {
            BackendKind::Local(store) => store.list_all_visit_requests(),
            BackendKind::Supabase(store) => match store.list_all_visit_requests() {
                Ok(value) => value,
                Err(error) => {
                    let missing = matches!(
                        error.code.as_str(),
                        "42P01" | "PGRST205" | "42703" | "PGRST204"
                    ) || error.message.contains("does not exist")
                        || error.message.contains("could not find the table")
                        || error.message.contains("schema cache");
                    if !missing && self.error.is_none() {
                        self.error = Some(error);
                    }
                    Vec::new()
                }
            },
        }
    }

    pub fn find_visit_request(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_visit_request(id)),
            BackendKind::Supabase(store) => store.find_visit_request(id),
        };
        self.record(result, None)
    }

    pub fn decide_visit_request(&mut self, id: &str, status: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.decide_visit_request(id, status)),
            BackendKind::Supabase(store) => store.decide_visit_request(id, status),
        };
        self.record(result, None)
    }

    pub fn mark_visit_request_seen(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.mark_visit_request_seen(id)),
            BackendKind::Supabase(store) => store.mark_visit_request_seen(id),
        };
        self.record(result, None)
    }

    pub fn list_posts(&mut self, status: Option<&str>) -> Vec<Value> {
        if self.failed() {
            return Vec::new();
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.list_posts(status)),
            BackendKind::Supabase(store) => store.list_posts(status),
        };
        self.record(result, Vec::new())
    }

    pub fn find_post(&mut self, id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.find_post(id)),
            BackendKind::Supabase(store) => store.find_post(id),
        };
        self.record(result, None)
    }

    pub fn create_post(
        &mut self,
        author_id: &str,
        title: &str,
        body: &str,
        image_url: &str,
        images: &[Value],
        status: &str,
    ) -> Value {
        if self.failed() {
            return Value::Null;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                Ok(store.create_post(author_id, title, body, image_url, images, status))
            }
            BackendKind::Supabase(store) => {
                store.create_post(author_id, title, body, image_url, images, status)
            }
        };
        self.record(result, Value::Null)
    }

    pub fn update_post(&mut self, id: &str, patch: Map<String, Value>) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.update_post(id, patch)),
            BackendKind::Supabase(store) => store.update_post(id, patch),
        };
        self.record(result, None)
    }

    pub fn delete_post(&mut self, id: &str) {
        if self.failed() {
            return;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => {
                store.delete_post(id);
                Ok(())
            }
            BackendKind::Supabase(store) => store.delete_post(id),
        };
        let _: () = self.record(result, ());
    }

    pub fn toggle_like(&mut self, post_id: &str, user_id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.toggle_like(post_id, user_id)),
            BackendKind::Supabase(store) => store.toggle_like(post_id, user_id),
        };
        self.record(result, None)
    }

    pub fn add_share(&mut self, post_id: &str, user_id: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.add_share(post_id, user_id)),
            BackendKind::Supabase(store) => store.add_share(post_id, user_id),
        };
        self.record(result, None)
    }

    pub fn create_comment(&mut self, post_id: &str, user_id: &str, body: &str) -> Option<Value> {
        if self.failed() {
            return None;
        }
        let result = match &mut self.kind {
            BackendKind::Local(store) => Ok(store.create_comment(post_id, user_id, body)),
            BackendKind::Supabase(store) => store.create_comment(post_id, user_id, body),
        };
        self.record(result, None)
    }
}

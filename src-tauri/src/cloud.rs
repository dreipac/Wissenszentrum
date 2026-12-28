//! Zugang zu Supabase (Server des Abgleichs).
//!
//! Die Adresse und der publishable key (früher „anon key“) stehen nicht im Quelltext. `build.rs` liest sie beim Bauen aus
//! der Umgebung (`WZ_SUPABASE_URL`, `WZ_SUPABASE_KEY`; in der CI aus GitHub-Secrets) oder aus `.env.local` und bettet sie
//! ein. Fehlen sie, läuft die App wie bisher lokal, nur ohne Abgleich.
//!
//! [`Http`] spricht mit dem Server (Anmeldung, `sync_push`/`sync_pull`, Storage) und ist der [`Remote`] des Abgleichs. Die
//! Aufrufe blockieren: aus async-Code nur über `spawn_blocking`. Das Passwort wird nie gespeichert, nur das Erneuerungs-Token
//! (über [`TokenStore`], später in der Schlüsselverwaltung des Betriebssystems).

#![allow(dead_code)] // wird von der Oberfläche verwendet (Schritt 2d)

use crate::syncer::{Change, Outcome, Page, Remote};
use crate::wire::Row;
use reqwest::blocking::{Client, RequestBuilder, Response};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Duration;

/// Adresse und Schlüssel des Projekts
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cloud {
    pub url: String,
    pub key: String,
}

/// Die eingebetteten Zugangsdaten; `None`, wenn die App ohne sie gebaut wurde.
pub fn config() -> Option<Cloud> {
    from_parts(option_env!("WZ_SUPABASE_URL"), option_env!("WZ_SUPABASE_KEY"))
}

fn from_parts(url: Option<&str>, key: Option<&str>) -> Option<Cloud> {
    let url = url?.trim().trim_end_matches('/');
    let key = key?.trim();
    if url.is_empty() || key.is_empty() || !url.starts_with("https://") {
        return None;
    }
    Some(Cloud { url: url.to_string(), key: key.to_string() })
}

// --- Angemeldeter Nutzer ----------------------------------------------------------------------------------------------

/// Was von einer Anmeldung auf dem Rechner bleibt
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct Saved {
    pub email: String,
    pub user_id: String,
    pub refresh_token: String,
}

/// Ablage für das Erneuerungs-Token
#[allow(dead_code)]
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Option<Saved>;
    fn save(&self, saved: &Saved) -> Result<(), String>;
    fn clear(&self);
}

struct Live {
    access: String,
    saved: Saved,
}

const BUCKET: &str = "sync-files";

#[allow(dead_code)]
pub struct Http {
    cloud: Cloud,
    client: Client,
    live: Mutex<Option<Live>>,
    store: Box<dyn TokenStore>,
}

/// Meldung aus der Antwort des Servers
fn message(v: &Value) -> String {
    for key in ["message", "msg", "error_description", "error"] {
        if let Some(s) = v.get(key).and_then(|m| m.as_str()) {
            return s.to_string();
        }
    }
    v.to_string()
}

fn net_err(e: reqwest::Error) -> String {
    if e.is_connect() || e.is_timeout() || e.is_request() {
        "Keine Verbindung zum Server".to_string()
    } else {
        format!("Netzwerkfehler: {e}")
    }
}

pub const AUTH_EXPIRED: &str = "Anmeldung abgelaufen, bitte neu anmelden";

#[allow(dead_code)]
impl Http {
    pub fn new(cloud: Cloud, store: Box<dyn TokenStore>) -> Result<Http, String> {
        let client = Client::builder().connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(120)).build().map_err(|e| e.to_string())?;
        Ok(Http { cloud, client, live: Mutex::new(None), store })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.cloud.url)
    }

    /// Angemeldeter Nutzer (E-Mail, Kennung), falls es ihn gibt
    pub fn who(&self) -> Option<Saved> {
        if let Some(l) = self.live.lock().ok()?.as_ref() {
            return Some(l.saved.clone());
        }
        self.store.load()
    }

    pub fn login(&self, email: &str, password: &str) -> Result<Saved, String> {
        let live = self.token_request("password", json!({ "email": email.trim(), "password": password }))?;
        let saved = live.saved.clone();
        self.store.save(&saved)?;
        *self.live.lock().map_err(|_| "gesperrt")? = Some(live);
        Ok(saved)
    }

    pub fn logout(&self) {
        self.store.clear();
        if let Ok(mut l) = self.live.lock() {
            *l = None;
        }
    }

    fn token_request(&self, grant: &str, body: Value) -> Result<Live, String> {
        let resp = self.client.post(self.url(&format!("/auth/v1/token?grant_type={grant}"))).header("apikey", &self.cloud.key).json(&body).send().map_err(net_err)?;
        let status = resp.status();
        let v: Value = resp.json().unwrap_or(Value::Null);
        if !status.is_success() {
            return Err(if status.as_u16() == 400 || status.as_u16() == 401 || status.as_u16() == 422 {
                if grant == "password" { "E-Mail oder Passwort stimmen nicht".to_string() } else { AUTH_EXPIRED.to_string() }
            } else {
                format!("Anmeldung fehlgeschlagen: {}", message(&v))
            });
        }
        let get = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|s| s.to_string());
        Ok(Live {
            access: get("access_token").ok_or("Antwort ohne Zugangs-Token")?,
            saved: Saved {
                email: v.pointer("/user/email").and_then(|x| x.as_str()).unwrap_or_default().to_string(),
                user_id: v.pointer("/user/id").and_then(|x| x.as_str()).ok_or("Antwort ohne Nutzerkennung")?.to_string(),
                refresh_token: get("refresh_token").ok_or("Antwort ohne Erneuerungs-Token")?,
            },
        })
    }

    /// Zugangs-Token erneuern (das Erneuerungs-Token wechselt dabei und wird neu abgelegt)
    fn refresh(&self) -> Result<(), String> {
        let current = {
            let guard = self.live.lock().map_err(|_| "gesperrt")?;
            guard.as_ref().map(|l| l.saved.clone())
        }
        .or_else(|| self.store.load())
        .ok_or(AUTH_EXPIRED)?;
        let live = self.token_request("refresh_token", json!({ "refresh_token": current.refresh_token }))?;
        self.store.save(&live.saved)?;
        *self.live.lock().map_err(|_| "gesperrt")? = Some(live);
        Ok(())
    }

    /// Anfrage mit Anmeldung; bei „abgelaufen“ einmal erneuern und wiederholen
    fn authed(&self, build: &dyn Fn(&str, &str) -> RequestBuilder) -> Result<Response, String> {
        for attempt in 0..2 {
            let have = self.live.lock().map_err(|_| "gesperrt")?.as_ref().map(|l| (l.access.clone(), l.saved.user_id.clone()));
            let (token, user) = match have {
                Some(h) => h,
                None => {
                    self.refresh()?;
                    continue;
                }
            };
            let resp = build(&token, &user).header("apikey", &self.cloud.key).bearer_auth(&token).send().map_err(net_err)?;
            if resp.status().as_u16() == 401 && attempt == 0 {
                self.refresh()?;
                continue;
            }
            if resp.status().as_u16() == 401 {
                return Err(AUTH_EXPIRED.to_string());
            }
            return Ok(resp);
        }
        Err(AUTH_EXPIRED.to_string())
    }

    fn rpc(&self, name: &str, body: Value) -> Result<Value, String> {
        let resp = self.authed(&|_, _| self.client.post(self.url(&format!("/rest/v1/rpc/{name}"))).json(&body))?;
        let status = resp.status();
        let v: Value = resp.json().map_err(|e| format!("Antwort nicht lesbar: {e}"))?;
        if !status.is_success() {
            return Err(format!("Server: {}", message(&v)));
        }
        Ok(v)
    }
}

pub(crate) fn change_json(c: &Change) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("tbl".into(), c.tbl.clone().into());
    o.insert("id".into(), c.id.clone().into());
    if let Some(r) = c.base_rev {
        o.insert("base_rev".into(), r.into());
    }
    if let Some(f) = &c.full {
        o.insert("full".into(), Value::Object(f.clone()));
    }
    o.insert("patch".into(), Value::Object(c.patch.clone()));
    if c.merge {
        o.insert("merge".into(), true.into());
    }
    if c.deleted {
        o.insert("deleted".into(), true.into());
    }
    Value::Object(o)
}

fn outcome_of(v: &Value) -> Outcome {
    Outcome {
        status: v.get("status").and_then(|s| s.as_str()).unwrap_or("error").to_string(),
        rev: v.get("rev").and_then(|r| r.as_i64()),
        row: v.get("row").and_then(|r| r.as_object()).cloned(),
        error: v.get("error").and_then(|e| e.as_str()).map(|s| s.to_string()),
    }
}

impl Remote for Http {
    fn push(&self, device: &str, device_name: &str, changes: &[Change]) -> Result<Vec<Outcome>, String> {
        let body = json!({ "p_device": device, "p_device_name": device_name, "p_changes": changes.iter().map(change_json).collect::<Vec<_>>() });
        let v = self.rpc("sync_push", body)?;
        Ok(v.as_array().ok_or("Antwort des Servers ist keine Liste")?.iter().map(outcome_of).collect())
    }

    fn pull(&self, since: i64, limit: i64) -> Result<Page, String> {
        let v = self.rpc("sync_pull", json!({ "p_since": since, "p_limit": limit }))?;
        let rows = v
            .get("rows")
            .and_then(|r| r.as_array())
            .ok_or("Antwort ohne Zeilen")?
            .iter()
            .filter_map(|e| Some((e.get("tbl")?.as_str()?.to_string(), e.get("row")?.as_object()?.clone() as Row)))
            .collect();
        Ok(Page { rows, next: v.get("next").and_then(|n| n.as_i64()).unwrap_or(since), more: v.get("more").and_then(|m| m.as_bool()).unwrap_or(false) })
    }

    fn upload(&self, sha: &str, bytes: &[u8]) -> Result<(), String> {
        let resp = self.authed(&|_, user| {
            self.client.post(self.url(&format!("/storage/v1/object/{BUCKET}/{user}/{sha}"))).header("content-type", "application/octet-stream").header("x-upsert", "false").body(bytes.to_vec())
        })?;
        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let v: Value = resp.json().unwrap_or(Value::Null);
        // Gleicher Inhalt liegt schon dort (die Datei heißt wie ihre Prüfsumme): nichts zu tun
        if status.as_u16() == 409 || v.get("statusCode").map(|c| c == "409" || c == 409).unwrap_or(false) || message(&v).contains("already exists") {
            return Ok(());
        }
        Err(format!("Datei konnte nicht hochgeladen werden: {}", message(&v)))
    }

    fn download(&self, sha: &str) -> Result<Vec<u8>, String> {
        let resp = self.authed(&|_, user| self.client.get(self.url(&format!("/storage/v1/object/authenticated/{BUCKET}/{user}/{sha}"))))?;
        if !resp.status().is_success() {
            let v: Value = resp.json().unwrap_or(Value::Null);
            return Err(format!("Datei konnte nicht geladen werden: {}", message(&v)));
        }
        let bytes = resp.bytes().map_err(net_err)?.to_vec();
        if crate::wire::sha256_hex(&bytes) != sha {
            return Err("Heruntergeladene Datei stimmt nicht mit ihrer Prüfsumme überein".into());
        }
        Ok(bytes)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::syncer::{Change, Remote};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    #[test]
    fn needs_both_values_and_a_secure_address() {
        assert_eq!(from_parts(Some("https://x.supabase.co/"), Some(" k ")), Some(Cloud { url: "https://x.supabase.co".into(), key: "k".into() }));
        assert_eq!(from_parts(None, Some("k")), None);
        assert_eq!(from_parts(Some("https://x.supabase.co"), None), None);
        assert_eq!(from_parts(Some("http://x.supabase.co"), Some("k")), None, "nur verschlüsselt");
        assert_eq!(from_parts(Some("https://x.supabase.co"), Some("  ")), None);
    }

    // --- Mit einem kleinen Server auf diesem Rechner ---

    #[derive(Default)]
    struct Log {
        requests: Vec<(String, String, Vec<(String, String)>, Vec<u8>)>,
    }

    struct Mock {
        base: String,
        log: Arc<Mutex<Log>>,
        /// gültiges Zugangs-Token; wechselt bei jeder Erneuerung
        token: Arc<Mutex<String>>,
        files: Arc<Mutex<std::collections::HashMap<String, Vec<u8>>>>,
    }

    fn mock() -> Mock {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let log = Arc::new(Mutex::new(Log::default()));
        let token = Arc::new(Mutex::new("tok1".to_string()));
        let files = Arc::new(Mutex::new(std::collections::HashMap::new()));
        let (l, t, f) = (log.clone(), token.clone(), files.clone());
        std::thread::spawn(move || {
            let mut refreshes = 1;
            for mut req in server.incoming_requests() {
                let mut body = Vec::new();
                std::io::Read::read_to_end(req.as_reader(), &mut body).unwrap();
                let url = req.url().to_string();
                let method = req.method().to_string();
                let headers: Vec<(String, String)> = req.headers().iter().map(|h| (h.field.to_string().to_lowercase(), h.value.to_string())).collect();
                l.lock().unwrap().requests.push((method.clone(), url.clone(), headers.clone(), body.clone()));
                let header = |n: &str| headers.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap_or_default();
                let reply = |req: tiny_http::Request, code: u16, v: Value| {
                    let _ = req.respond(tiny_http::Response::from_string(v.to_string()).with_status_code(code).with_header(tiny_http::Header::from_bytes("content-type", "application/json").unwrap()));
                };
                if header("apikey") != "pub-key" {
                    reply(req, 401, json!({"message": "No API key"}));
                    continue;
                }
                if url.starts_with("/auth/v1/token?grant_type=password") {
                    let b: Value = serde_json::from_slice(&body).unwrap();
                    if b["password"] != "richtig" {
                        reply(req, 400, json!({"error": "invalid_grant", "error_description": "Invalid login credentials"}));
                    } else {
                        *t.lock().unwrap() = "tok1".into();
                        reply(req, 200, json!({"access_token": "tok1", "refresh_token": "ref1", "user": {"id": "u-1", "email": b["email"]}}));
                    }
                    continue;
                }
                if url.starts_with("/auth/v1/token?grant_type=refresh_token") {
                    let b: Value = serde_json::from_slice(&body).unwrap();
                    if b["refresh_token"] != format!("ref{refreshes}") {
                        reply(req, 400, json!({"error": "invalid_grant"}));
                    } else {
                        refreshes += 1;
                        *t.lock().unwrap() = format!("tok{refreshes}");
                        reply(req, 200, json!({"access_token": format!("tok{refreshes}"), "refresh_token": format!("ref{refreshes}"), "user": {"id": "u-1", "email": "a@b.c"}}));
                    }
                    continue;
                }
                if header("authorization") != format!("Bearer {}", t.lock().unwrap()) {
                    reply(req, 401, json!({"code": "PGRST301", "message": "JWT expired"}));
                    continue;
                }
                if url == "/rest/v1/rpc/sync_push" {
                    let b: Value = serde_json::from_slice(&body).unwrap();
                    let outs: Vec<Value> = b["p_changes"].as_array().unwrap().iter().map(|c| json!({"tbl": c["tbl"], "id": c["id"], "status": "ok", "rev": 1, "seq": 1, "deleted": false})).collect();
                    reply(req, 200, Value::Array(outs));
                } else if url == "/rest/v1/rpc/sync_pull" {
                    reply(req, 200, json!({"rows": [{"tbl": "buckets", "row": {"id": "b-1", "name": "X", "sync_rev": 3, "sync_seq": 7, "deleted_at": null}}], "next": 7, "more": false}));
                } else if url.starts_with("/storage/v1/object/sync-files/u-1/") && method == "POST" {
                    let name = url.rsplit('/').next().unwrap().to_string();
                    if f.lock().unwrap().contains_key(&name) {
                        reply(req, 400, json!({"statusCode": "409", "error": "Duplicate", "message": "The resource already exists"}));
                    } else {
                        f.lock().unwrap().insert(name, body);
                        reply(req, 200, json!({"Key": "ok"}));
                    }
                } else if url.starts_with("/storage/v1/object/authenticated/sync-files/u-1/") {
                    let name = url.rsplit('/').next().unwrap().to_string();
                    match f.lock().unwrap().get(&name) {
                        Some(b) => {
                            let _ = req.respond(tiny_http::Response::from_data(b.clone()));
                        }
                        None => reply(req, 404, json!({"message": "Object not found"})),
                    }
                } else {
                    reply(req, 404, json!({"message": "nicht gefunden"}));
                }
            }
        });
        Mock { base, log, token, files }
    }

    #[derive(Default, Clone)]
    struct Memory(Arc<Mutex<Option<Saved>>>);

    impl TokenStore for Memory {
        fn load(&self) -> Option<Saved> {
            self.0.lock().unwrap().clone()
        }
        fn save(&self, s: &Saved) -> Result<(), String> {
            *self.0.lock().unwrap() = Some(s.clone());
            Ok(())
        }
        fn clear(&self) {
            *self.0.lock().unwrap() = None;
        }
    }

    fn client(m: &Mock, store: &Memory) -> Http {
        Http::new(Cloud { url: m.base.clone(), key: "pub-key".into() }, Box::new(store.clone())).unwrap()
    }

    fn change() -> Change {
        let mut full = Row::new();
        full.insert("name".into(), "B".into());
        Change { tbl: "buckets".into(), id: "b-1".into(), base_rev: None, full: Some(full.clone()), patch: full, merge: false, deleted: false }
    }

    #[test]
    fn login_keeps_only_the_refresh_token_and_wrong_passwords_are_refused() {
        let (m, store) = (mock(), Memory::default());
        let http = client(&m, &store);
        assert_eq!(http.login("a@b.c", "falsch").unwrap_err(), "E-Mail oder Passwort stimmen nicht");
        assert!(store.load().is_none());
        let saved = http.login("a@b.c", "richtig").unwrap();
        assert_eq!((saved.user_id.as_str(), saved.refresh_token.as_str()), ("u-1", "ref1"));
        assert_eq!(store.load(), Some(saved));
        let sent: String = m.log.lock().unwrap().requests.iter().map(|r| String::from_utf8_lossy(&r.3).to_string()).collect();
        assert!(!sent.contains("tok1"), "das Zugangs-Token wird nicht abgelegt");
        http.logout();
        assert!(store.load().is_none() && http.who().is_none());
    }

    #[test]
    fn push_and_pull_speak_the_documented_format() {
        let (m, store) = (mock(), Memory::default());
        let http = client(&m, &store);
        http.login("a@b.c", "richtig").unwrap();
        let out = http.push("dev-1", "Rechner", &[change()]).unwrap();
        assert_eq!((out[0].status.as_str(), out[0].rev), ("ok", Some(1)));
        let page = http.pull(3, 500).unwrap();
        assert_eq!((page.next, page.more, page.rows.len()), (7, false, 1));
        assert_eq!(page.rows[0].0, "buckets");

        let log = m.log.lock().unwrap();
        let push = log.requests.iter().find(|r| r.1 == "/rest/v1/rpc/sync_push").unwrap();
        let body: Value = serde_json::from_slice(&push.3).unwrap();
        assert_eq!(body["p_device"], "dev-1");
        assert_eq!(body["p_changes"][0]["full"]["name"], "B");
        assert!(body["p_changes"][0].get("base_rev").is_none(), "neue Zeile ohne Fassung");
        assert!(body["p_changes"][0].get("deleted").is_none());
        assert!(push.2.contains(&("apikey".into(), "pub-key".into())) && push.2.contains(&("authorization".into(), "Bearer tok1".into())));
        let pull: Value = serde_json::from_slice(&log.requests.iter().find(|r| r.1 == "/rest/v1/rpc/sync_pull").unwrap().3).unwrap();
        assert_eq!((pull["p_since"].as_i64(), pull["p_limit"].as_i64()), (Some(3), Some(500)));
    }

    #[test]
    fn an_expired_token_is_renewed_once_and_the_new_refresh_token_is_kept() {
        let (m, store) = (mock(), Memory::default());
        let http = client(&m, &store);
        http.login("a@b.c", "richtig").unwrap();
        *m.token.lock().unwrap() = "anderes".into(); // der Server kennt das Token nicht mehr
        // erste Anfrage scheitert mit 401, wird erneuert und wiederholt
        assert_eq!(http.push("d", "", &[change()]).unwrap()[0].status, "ok");
        assert_eq!(store.load().unwrap().refresh_token, "ref2", "das neue Erneuerungs-Token ersetzt das alte");
        // ein frischer Start (nur das Erneuerungs-Token auf der Platte) kommt ohne Passwort aus
        let again = client(&m, &store);
        assert_eq!(again.who().unwrap().email.as_str(), "a@b.c");
        assert_eq!(again.pull(0, 10).unwrap().next, 7);
        assert_eq!(store.load().unwrap().refresh_token, "ref3");
    }

    #[test]
    fn a_revoked_login_asks_for_a_new_sign_in() {
        let (m, store) = (mock(), Memory::default());
        store.save(&Saved { email: "a@b.c".into(), user_id: "u-1".into(), refresh_token: "alt".into() }).unwrap();
        let http = client(&m, &store);
        assert_eq!(http.pull(0, 10).err().unwrap(), AUTH_EXPIRED);
        let none = Http::new(Cloud { url: m.base.clone(), key: "pub-key".into() }, Box::new(Memory::default())).unwrap();
        assert_eq!(none.pull(0, 10).err().unwrap(), AUTH_EXPIRED, "ohne Anmeldung");
    }

    #[test]
    fn unreachable_servers_are_reported_as_missing_connection() {
        let http = Http::new(Cloud { url: "http://127.0.0.1:9".into(), key: "k".into() }, Box::new(Memory::default())).unwrap();
        assert_eq!(http.login("a@b.c", "x").unwrap_err(), "Keine Verbindung zum Server");
    }

    #[test]
    fn files_go_to_the_users_folder_by_checksum_and_are_verified_on_the_way_back() {
        let (m, store) = (mock(), Memory::default());
        let http = client(&m, &store);
        http.login("a@b.c", "richtig").unwrap();
        let sha = crate::wire::sha256_hex(b"inhalt");
        http.upload(&sha, b"inhalt").unwrap();
        http.upload(&sha, b"inhalt").unwrap(); // gibt es schon: kein Fehler
        assert_eq!(m.files.lock().unwrap().len(), 1);
        assert_eq!(http.download(&sha).unwrap(), b"inhalt");
        assert!(http.download(&crate::wire::sha256_hex(b"fehlt")).is_err());
        // beschädigte Datei auf dem Server wird erkannt
        m.files.lock().unwrap().insert(sha.clone(), b"kaputt".to_vec());
        assert!(http.download(&sha).unwrap_err().contains("Prüfsumme"));
    }
}

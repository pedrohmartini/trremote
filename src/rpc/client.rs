use std::sync::Mutex;

use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::ConnectionConfig;
use crate::rpc::types::*;

const SESSION_HEADER: &str = "X-Transmission-Session-Id";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("falha de conexão: {0}")]
    Http(#[from] reqwest::Error),
    #[error("usuário ou senha inválidos")]
    Unauthorized,
    #[error("resposta inesperada do servidor: HTTP {0}")]
    Status(StatusCode),
    #[error("o servidor recusou a requisição: {0}")]
    Rpc(String),
    #[error("resposta inválida: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("não foi possível preparar a conexão: {0}")]
    Setup(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Quais torrents uma ação afeta.
#[derive(Debug, Clone)]
pub enum Ids {
    All,
    /// Só os que mudaram recentemente (traz também a lista de removidos).
    RecentlyActive,
    List(Vec<i64>),
}

impl Ids {
    fn to_value(&self) -> Option<Value> {
        match self {
            Ids::All => None,
            Ids::RecentlyActive => Some(json!("recently-active")),
            Ids::List(v) => Some(json!(v)),
        }
    }
}

#[derive(Serialize)]
struct Request<'a> {
    method: &'a str,
    #[serde(skip_serializing_if = "Value::is_null")]
    arguments: Value,
}

#[derive(Deserialize)]
struct Response {
    result: String,
    #[serde(default)]
    arguments: Value,
}

/// Alguns servidores mandam inteiros como decimais (ex.: `100.0`), o que o serde
/// recusa em campos inteiros. Campos decimais aceitam inteiros normalmente.
fn integral_floats_to_int(value: &mut Value) {
    match value {
        Value::Number(n) if n.is_f64() => {
            // Acima de 2^53 o f64 já não representa inteiros com exatidão.
            if let Some(f) = n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() <= 9_007_199_254_740_992.0) {
                *value = Value::from(f as i64);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(integral_floats_to_int),
        Value::Object(map) => map.values_mut().for_each(integral_floats_to_int),
        _ => {}
    }
}

pub struct Client {
    /// Erro guardado (em vez de pânico) se o cliente HTTP não puder ser criado,
    /// por exemplo sem certificados de CA no sistema.
    http: std::result::Result<reqwest::Client, String>,
    config: ConnectionConfig,
    session_id: Mutex<Option<String>>,
}

impl Client {
    pub fn new(config: ConnectionConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(config.timeout_secs.max(1)))
            .danger_accept_invalid_certs(config.accept_invalid_certs)
            .build()
            .map_err(|e| {
                let mut msg = e.to_string();
                let mut src = std::error::Error::source(&e);
                while let Some(s) = src {
                    msg = format!("{msg}: {s}");
                    src = s.source();
                }
                msg
            });
        Self { http, config, session_id: Mutex::new(None) }
    }

    pub fn config(&self) -> &ConnectionConfig {
        &self.config
    }

    /// Chamada genérica. Cuida do token anti-CSRF (HTTP 409) automaticamente.
    pub async fn call<T: DeserializeOwned>(&self, method: &str, arguments: Value) -> Result<T> {
        let body = Request { method, arguments };
        let http = self.http.as_ref().map_err(|e| Error::Setup(e.clone()))?;
        for _ in 0..2 {
            let mut req = http.post(&self.config.url).json(&body);
            if let Some(user) = &self.config.username {
                req = req.basic_auth(user, self.config.password.as_deref());
            }
            if let Some(id) = self.session_id.lock().unwrap().clone() {
                req = req.header(SESSION_HEADER, id);
            }
            let resp = req.send().await?;
            match resp.status() {
                StatusCode::CONFLICT => {
                    let id = resp
                        .headers()
                        .get(SESSION_HEADER)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    *self.session_id.lock().unwrap() = id;
                    continue;
                }
                StatusCode::UNAUTHORIZED => return Err(Error::Unauthorized),
                s if !s.is_success() => return Err(Error::Status(s)),
                _ => {}
            }
            let parsed: Response = resp.json().await?;
            if parsed.result != "success" {
                return Err(Error::Rpc(parsed.result));
            }
            let mut arguments = parsed.arguments;
            integral_floats_to_int(&mut arguments);
            return Ok(serde_json::from_value(arguments)?);
        }
        Err(Error::Status(StatusCode::CONFLICT))
    }

    async fn action(&self, method: &str, ids: &Ids, extra: Value) -> Result<()> {
        let mut args = match extra {
            Value::Object(m) => m,
            _ => Default::default(),
        };
        if let Some(v) = ids.to_value() {
            args.insert("ids".into(), v);
        }
        let _: Value = self.call(method, Value::Object(args)).await?;
        Ok(())
    }

    // ---- Sessão ----

    pub async fn session_get(&self) -> Result<Session> {
        self.call("session-get", Value::Null).await
    }

    pub async fn session_set(&self, changes: Value) -> Result<()> {
        let _: Value = self.call("session-set", changes).await?;
        Ok(())
    }

    pub async fn session_stats(&self) -> Result<SessionStats> {
        self.call("session-stats", Value::Null).await
    }

    pub async fn port_test(&self) -> Result<bool> {
        let v: Value = self.call("port-test", Value::Null).await?;
        Ok(v["port-is-open"].as_bool().unwrap_or(false))
    }

    pub async fn blocklist_update(&self) -> Result<i64> {
        let v: Value = self.call("blocklist-update", Value::Null).await?;
        Ok(v["blocklist-size"].as_i64().unwrap_or(0))
    }

    pub async fn free_space(&self, path: &str) -> Result<i64> {
        let v: Value = self.call("free-space", json!({ "path": path })).await?;
        Ok(v["size-bytes"].as_i64().unwrap_or(0))
    }

    // ---- Torrents ----

    pub async fn torrent_get(&self, ids: &Ids, fields: &[&str]) -> Result<TorrentGet> {
        let mut args = json!({ "fields": fields });
        if let Some(v) = ids.to_value() {
            args["ids"] = v;
        }
        self.call("torrent-get", args).await
    }

    pub async fn torrent_start(&self, ids: &Ids) -> Result<()> {
        self.action("torrent-start", ids, Value::Null).await
    }
    pub async fn torrent_start_now(&self, ids: &Ids) -> Result<()> {
        self.action("torrent-start-now", ids, Value::Null).await
    }
    pub async fn torrent_stop(&self, ids: &Ids) -> Result<()> {
        self.action("torrent-stop", ids, Value::Null).await
    }
    pub async fn torrent_verify(&self, ids: &Ids) -> Result<()> {
        self.action("torrent-verify", ids, Value::Null).await
    }
    pub async fn torrent_reannounce(&self, ids: &Ids) -> Result<()> {
        self.action("torrent-reannounce", ids, Value::Null).await
    }
    pub async fn torrent_remove(&self, ids: &Ids, delete_local_data: bool) -> Result<()> {
        self.action("torrent-remove", ids, json!({ "delete-local-data": delete_local_data }))
            .await
    }
    pub async fn torrent_set(&self, ids: &Ids, changes: Value) -> Result<()> {
        self.action("torrent-set", ids, changes).await
    }
    pub async fn torrent_set_location(&self, ids: &Ids, location: &str, move_data: bool) -> Result<()> {
        self.action("torrent-set-location", ids, json!({ "location": location, "move": move_data }))
            .await
    }
    pub async fn torrent_rename_path(&self, id: i64, path: &str, name: &str) -> Result<()> {
        self.action("torrent-rename-path", &Ids::List(vec![id]), json!({ "path": path, "name": name }))
            .await
    }

    /// `source` é um link magnet/URL ou o conteúdo de um arquivo .torrent.
    pub async fn torrent_add(&self, source: AddSource, opts: AddOptions) -> Result<Value> {
        let mut args = serde_json::to_value(&opts)?;
        match source {
            AddSource::Url(u) => args["filename"] = json!(u),
            AddSource::Metainfo(bytes) => {
                use base64::Engine;
                args["metainfo"] = json!(base64::engine::general_purpose::STANDARD.encode(bytes));
            }
        }
        self.call("torrent-add", args).await
    }

    pub async fn queue_move(&self, ids: &Ids, dir: QueueMove) -> Result<()> {
        let method = match dir {
            QueueMove::Top => "queue-move-top",
            QueueMove::Up => "queue-move-up",
            QueueMove::Down => "queue-move-down",
            QueueMove::Bottom => "queue-move-bottom",
        };
        self.action(method, ids, Value::Null).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_integers_sent_as_floats() {
        let mut v = json!({
            "speed-limit-down": 100.0,
            "torrents": [{ "id": 1.0, "uploadLimit": 100.0, "percentDone": 1.0, "uploadRatio": 0.5 }],
        });
        integral_floats_to_int(&mut v);
        let session: Session = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(session.speed_limit_down, 100);
        let get: TorrentGet = serde_json::from_value(v).unwrap();
        assert_eq!(get.torrents[0].upload_limit, 100);
        assert_eq!(get.torrents[0].percent_done, 1.0);
        assert_eq!(get.torrents[0].upload_ratio, 0.5);
    }
}

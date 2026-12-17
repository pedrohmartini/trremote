//! Configurações do app (perfis de conexão, preferências locais e estado da
//! interface), salvas em `~/.config/trremote/settings.json`.

use std::cell::RefCell;
use std::path::PathBuf;

use gtk::glib;
use serde::{Deserialize, Serialize};
use trremote::config::ConnectionConfig;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub rpc_path: String,
    pub ssl: bool,
    pub validate_ssl: bool,
    pub username: String,
    pub password: String,
    pub auto_connect: bool,
    pub timeout_secs: u32,
    /// Pastas de destino sugeridas ao adicionar/mover torrents.
    pub download_dirs: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            name: "Padrão".into(),
            host: "localhost".into(),
            port: 9091,
            rpc_path: "/transmission/rpc".into(),
            ssl: false,
            validate_ssl: true,
            username: String::new(),
            password: String::new(),
            auto_connect: true,
            timeout_secs: 30,
            download_dirs: Vec::new(),
        }
    }
}

impl Profile {
    pub fn url(&self) -> String {
        let scheme = if self.ssl { "https" } else { "http" };
        let host = if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]", self.host) // IPv6
        } else {
            self.host.clone()
        };
        let path = if self.rpc_path.starts_with('/') {
            self.rpc_path.clone()
        } else {
            format!("/{}", self.rpc_path)
        };
        format!("{scheme}://{host}:{}{path}", self.port)
    }

    pub fn connection(&self) -> ConnectionConfig {
        let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
        ConnectionConfig {
            url: self.url(),
            username: opt(&self.username),
            password: opt(&self.password),
            timeout_secs: self.timeout_secs.max(1) as u64,
            accept_invalid_certs: self.ssl && !self.validate_ssl,
        }
    }

    /// Cria um perfil a partir de uma URL completa (usado para importar o `.env`).
    pub fn from_connection(c: &ConnectionConfig) -> Self {
        let mut p = Profile::default();
        let (scheme, rest) = c.url.split_once("://").unwrap_or(("http", c.url.as_str()));
        p.ssl = scheme == "https";
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/transmission/rpc"),
        };
        p.rpc_path = path.to_string();
        let (host, port) = if let Some(end) = authority.find(']') {
            let host = authority[1..end].to_string();
            let port = authority[end + 1..].strip_prefix(':').and_then(|p| p.parse().ok());
            (host, port)
        } else {
            match authority.rsplit_once(':') {
                Some((h, port)) => (h.to_string(), port.parse().ok()),
                None => (authority.to_string(), None),
            }
        };
        p.host = host;
        p.port = port.unwrap_or(if p.ssl { 443 } else { 9091 });
        p.username = c.username.clone().unwrap_or_default();
        p.password = c.password.clone().unwrap_or_default();
        p
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ColumnState {
    pub id: String,
    pub visible: bool,
    pub width: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
    pub paned_position: i32,
    pub sidebar_visible: bool,
    pub details_visible: bool,
    pub details_page: String,
    /// Ordem, visibilidade e largura das colunas da lista.
    pub columns: Vec<ColumnState>,
    pub sort_column: String,
    pub sort_descending: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 760,
            maximized: false,
            paned_position: 400,
            sidebar_visible: true,
            details_visible: true,
            details_page: "general".into(),
            columns: Vec::new(),
            sort_column: "name".into(),
            sort_descending: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub profiles: Vec<Profile>,
    pub current_profile: usize,

    // Atualização
    pub update_interval: u32,
    pub full_update_every: u32,
    pub update_active_only: bool,

    // Adicionar torrents
    pub add_options_dialog: bool,
    pub add_start_paused: bool,
    pub delete_torrent_after_add: bool,

    // Notificações
    pub notify_added: bool,
    pub notify_complete: bool,

    // Início com o computador
    pub autostart: bool,
    pub start_in_tray: bool,

    // Bandeja
    pub show_tray: bool,
    pub minimize_to_tray: bool,

    // Exibição
    pub show_tracker_filters: bool,
    pub show_dir_filters: bool,

    pub ui: UiState,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            profiles: vec![Profile::default()],
            current_profile: 0,
            update_interval: 3,
            full_update_every: 10,
            update_active_only: true,
            add_options_dialog: true,
            add_start_paused: false,
            delete_torrent_after_add: false,
            notify_added: true,
            notify_complete: true,
            autostart: false,
            start_in_tray: false,
            show_tray: false,
            minimize_to_tray: false,
            show_tracker_filters: true,
            show_dir_filters: true,
            ui: UiState::default(),
        }
    }
}

impl Settings {
    pub fn profile(&self) -> &Profile {
        &self.profiles[self.current_profile.min(self.profiles.len() - 1)]
    }

    fn path() -> PathBuf {
        if let Ok(p) = std::env::var("TRR_CONFIG") {
            return PathBuf::from(p);
        }
        glib::user_config_dir().join("trremote").join("settings.json")
    }

    /// Carrega do disco. Na primeira execução, importa a conexão do `.env`.
    pub fn load() -> Self {
        let path = Self::path();
        let mut s = match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!("Configurações inválidas em {}: {e}. Usando o padrão.", path.display());
                Settings::default()
            }),
            Err(_) => {
                let mut s = Settings::default();
                let env = ConnectionConfig::from_env();
                s.profiles = vec![Profile { name: "Local".into(), ..Profile::from_connection(&env) }];
                s.save();
                s
            }
        };
        if s.profiles.is_empty() {
            s.profiles.push(Profile::default());
        }
        s.current_profile = s.current_profile.min(s.profiles.len() - 1);
        s.update_interval = s.update_interval.clamp(1, 3600);
        s.full_update_every = s.full_update_every.max(1);
        s
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = match serde_json::to_string_pretty(self) {
            Ok(t) => t,
            Err(e) => return eprintln!("Falha ao serializar as configurações: {e}"),
        };
        // Escreve num temporário e renomeia, com permissão só para o usuário
        // (o arquivo guarda senhas).
        let tmp = path.with_extension("json.tmp");
        let result = (|| -> std::io::Result<()> {
            use std::io::Write;
            #[cfg(unix)]
            let mut f = {
                use std::os::unix::fs::OpenOptionsExt;
                std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?
            };
            #[cfg(not(unix))]
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&tmp, &path)
        })();
        if let Err(e) = result {
            eprintln!("Falha ao salvar {}: {e}", path.display());
        }
    }
}

thread_local! {
    static SETTINGS: RefCell<Option<Settings>> = const { RefCell::new(None) };
}

/// Lê as configurações globais (carrega na primeira chamada).
pub fn get() -> Settings {
    SETTINGS.with(|s| s.borrow_mut().get_or_insert_with(Settings::load).clone())
}

/// Altera e salva as configurações globais.
pub fn update(f: impl FnOnce(&mut Settings)) {
    SETTINGS.with(|s| {
        let mut s = s.borrow_mut();
        let settings = s.get_or_insert_with(Settings::load);
        let before = settings.clone();
        f(settings);
        if *settings != before {
            settings.save();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_roundtrip() {
        let c = ConnectionConfig {
            url: "https://seed.box:8443/custom/rpc".into(),
            username: Some("u".into()),
            ..Default::default()
        };
        let p = Profile::from_connection(&c);
        assert_eq!((p.host.as_str(), p.port, p.ssl), ("seed.box", 8443, true));
        assert_eq!(p.url(), c.url);
        assert_eq!(p.username, "u");

        let v6 = Profile::from_connection(&ConnectionConfig { url: "http://[::1]:9091/transmission/rpc".into(), ..Default::default() });
        assert_eq!(v6.host, "::1");
        assert_eq!(v6.url(), "http://[::1]:9091/transmission/rpc");
    }

    #[test]
    fn save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.json");
        // SAFETY: teste isolado; nenhum outro teste lê TRR_CONFIG.
        unsafe { std::env::set_var("TRR_CONFIG", &path) };
        let mut s = Settings::default();
        s.update_interval = 7;
        s.profiles[0].password = "segredo".into();
        s.save();
        let loaded = Settings::load();
        assert_eq!(loaded.update_interval, 7);
        assert_eq!(loaded.profiles[0].password, "segredo");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }
}

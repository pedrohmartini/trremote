//! Configuração de uma conexão com o servidor.

#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionConfig {
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
    pub timeout_secs: u64,
    /// Aceitar certificados SSL inválidos/autoassinados.
    pub accept_invalid_certs: bool,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            url: "http://localhost:9091/transmission/rpc".into(),
            username: None,
            password: None,
            timeout_secs: 30,
            accept_invalid_certs: false,
        }
    }
}

impl ConnectionConfig {
    /// Lê `TRANSMISSION_URL`, `TRANSMISSION_USER` e `TRANSMISSION_PASS` (do `.env`, se houver).
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        let non_empty = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let default = Self::default();
        Self {
            url: non_empty("TRANSMISSION_URL").unwrap_or(default.url),
            username: non_empty("TRANSMISSION_USER"),
            password: non_empty("TRANSMISSION_PASS"),
            ..default
        }
    }
}

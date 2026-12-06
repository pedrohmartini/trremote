use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Campos pedidos para a lista principal (as mesmas colunas do original).
pub const LIST_FIELDS: &[&str] = &[
    "id", "name", "hashString", "status", "error", "errorString", "totalSize", "sizeWhenDone",
    "leftUntilDone", "percentDone", "metadataPercentComplete", "recheckProgress", "rateDownload",
    "rateUpload", "eta", "uploadedEver", "downloadedEver", "uploadRatio", "addedDate", "doneDate",
    "activityDate", "queuePosition", "downloadDir", "peersConnected", "peersSendingToUs",
    "peersGettingFromUs", "webseedsSendingToUs", "isFinished", "isPrivate", "trackerStats",
    "labels", "bandwidthPriority", "peersFrom",
];

/// Campos extras para o painel de detalhes do torrent selecionado.
pub const DETAIL_FIELDS: &[&str] = &[
    "id", "comment", "creator", "dateCreated", "magnetLink", "haveValid", "haveUnchecked",
    "corruptEver", "pieceCount", "pieceSize", "files", "fileStats", "priorities", "wanted",
    "peers", "peersFrom", "trackerStats", "uploadLimit", "uploadLimited", "downloadLimit",
    "downloadLimited", "honorsSessionLimits", "seedRatioMode", "seedRatioLimit",
    "seedIdleMode", "seedIdleLimit", "peer-limit",
];

/// Campos da lista + detalhes (para o painel do torrent selecionado).
pub fn all_fields() -> Vec<&'static str> {
    let mut v: Vec<&str> = LIST_FIELDS.to_vec();
    for f in DETAIL_FIELDS {
        if !v.contains(f) {
            v.push(f);
        }
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TorrentStatus {
    #[default]
    Stopped,
    CheckWait,
    Checking,
    DownloadWait,
    Downloading,
    SeedWait,
    Seeding,
}

impl TorrentStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stopped => "Pausado",
            Self::CheckWait => "Aguardando verificação",
            Self::Checking => "Verificando",
            Self::DownloadWait => "Na fila para baixar",
            Self::Downloading => "Baixando",
            Self::SeedWait => "Na fila para semear",
            Self::Seeding => "Semeando",
        }
    }
}

impl<'de> Deserialize<'de> for TorrentStatus {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match i64::deserialize(d)? {
            1 => Self::CheckWait,
            2 => Self::Checking,
            3 => Self::DownloadWait,
            4 => Self::Downloading,
            5 => Self::SeedWait,
            6 => Self::Seeding,
            _ => Self::Stopped,
        })
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Torrent {
    pub id: i64,
    pub name: String,
    pub hash_string: String,
    pub status: TorrentStatus,
    pub error: i64,
    pub error_string: String,
    pub total_size: i64,
    pub size_when_done: i64,
    pub left_until_done: i64,
    pub percent_done: f64,
    pub metadata_percent_complete: f64,
    pub recheck_progress: f64,
    pub rate_download: i64,
    pub rate_upload: i64,
    /// Segundos; -1 = indisponível, -2 = desconhecido.
    pub eta: i64,
    pub uploaded_ever: i64,
    pub downloaded_ever: i64,
    pub upload_ratio: f64,
    pub added_date: i64,
    pub done_date: i64,
    pub activity_date: i64,
    pub queue_position: i64,
    pub download_dir: String,
    pub peers_connected: i64,
    pub peers_sending_to_us: i64,
    pub peers_getting_from_us: i64,
    pub webseeds_sending_to_us: i64,
    pub is_finished: bool,
    pub is_private: bool,
    pub labels: Vec<String>,
    pub bandwidth_priority: i64,
    pub tracker_stats: Vec<TrackerStat>,

    // Detalhes
    pub comment: String,
    pub creator: String,
    pub date_created: i64,
    pub magnet_link: String,
    pub have_valid: i64,
    pub have_unchecked: i64,
    pub corrupt_ever: i64,
    pub piece_count: i64,
    pub piece_size: i64,
    pub files: Vec<TorrentFile>,
    pub file_stats: Vec<FileStat>,
    pub peers: Vec<Peer>,
    pub peers_from: Option<PeersFrom>,
    pub upload_limit: i64,
    pub upload_limited: bool,
    pub download_limit: i64,
    pub download_limited: bool,
    pub honors_session_limits: bool,
    pub seed_ratio_mode: i64,
    pub seed_ratio_limit: f64,
    pub seed_idle_mode: i64,
    pub seed_idle_limit: i64,
    #[serde(rename = "peer-limit")]
    pub peer_limit: i64,
}

impl Torrent {
    pub fn has_error(&self) -> bool {
        self.error != 0
    }
    pub fn is_active(&self) -> bool {
        self.rate_download > 0 || self.rate_upload > 0
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TorrentGet {
    pub torrents: Vec<Torrent>,
    /// Só vem preenchido quando se pede `Ids::RecentlyActive`.
    pub removed: Vec<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TorrentFile {
    pub name: String,
    pub length: i64,
    pub bytes_completed: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FileStat {
    pub bytes_completed: i64,
    pub wanted: bool,
    /// -1 baixa, 0 normal, 1 alta.
    pub priority: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Peer {
    pub address: String,
    pub port: i64,
    pub client_name: String,
    pub progress: f64,
    pub rate_to_client: i64,
    pub rate_to_peer: i64,
    pub is_encrypted: bool,
    pub is_downloading_from: bool,
    pub is_uploading_to: bool,
    pub flag_str: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PeersFrom {
    pub from_cache: i64,
    pub from_dht: i64,
    pub from_incoming: i64,
    pub from_lpd: i64,
    pub from_ltep: i64,
    pub from_pex: i64,
    pub from_tracker: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackerStat {
    pub id: i64,
    pub tier: i64,
    pub announce: String,
    pub scrape: String,
    pub host: String,
    pub last_announce_time: i64,
    pub last_announce_result: String,
    pub last_announce_peer_count: i64,
    pub last_scrape_time: i64,
    pub next_announce_time: i64,
    pub seeder_count: i64,
    pub leecher_count: i64,
    pub download_count: i64,
}

/// Resposta de `session-get`. Os campos mais usados vêm tipados; todo o resto
/// fica em `extra` (o diálogo de preferências do servidor lê/escreve por chave).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub struct Session {
    pub version: String,
    pub rpc_version: i64,
    pub download_dir: String,
    pub speed_limit_down: i64,
    pub speed_limit_down_enabled: bool,
    pub speed_limit_up: i64,
    pub speed_limit_up_enabled: bool,
    pub alt_speed_enabled: bool,
    pub alt_speed_down: i64,
    pub alt_speed_up: i64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionStats {
    pub active_torrent_count: i64,
    pub paused_torrent_count: i64,
    pub torrent_count: i64,
    pub download_speed: i64,
    pub upload_speed: i64,
    #[serde(rename = "cumulative-stats")]
    pub cumulative: TransferStats,
    #[serde(rename = "current-stats")]
    pub current: TransferStats,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransferStats {
    pub uploaded_bytes: i64,
    pub downloaded_bytes: i64,
    pub files_added: i64,
    pub session_count: i64,
    pub seconds_active: i64,
}

pub enum AddSource {
    Url(String),
    Metainfo(Vec<u8>),
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct AddOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<String>,
    pub paused: bool,
    #[serde(rename = "bandwidthPriority", skip_serializing_if = "Option::is_none")]
    pub bandwidth_priority: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files_unwanted: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub priority_high: Vec<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub priority_low: Vec<i64>,
}

#[derive(Debug, Clone, Copy)]
pub enum QueueMove {
    Top,
    Up,
    Down,
    Bottom,
}

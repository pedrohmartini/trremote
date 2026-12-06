//! Filtros da barra lateral (status, tracker e pasta).

use trremote::rpc::{Torrent, TorrentStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateFilter {
    All,
    Downloading,
    QueueDown,
    Seeding,
    QueueUp,
    Paused,
    Complete,
    Incomplete,
    Active,
    Checking,
    Error,
}

impl StateFilter {
    pub const ALL: [StateFilter; 11] = [
        Self::All, Self::Downloading, Self::QueueDown, Self::Seeding, Self::QueueUp,
        Self::Paused, Self::Complete, Self::Incomplete, Self::Active, Self::Checking, Self::Error,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Todos",
            Self::Downloading => "Baixando",
            Self::QueueDown => "Fila de download",
            Self::Seeding => "Semeando",
            Self::QueueUp => "Fila de upload",
            Self::Paused => "Pausados",
            Self::Complete => "Completos",
            Self::Incomplete => "Incompletos",
            Self::Active => "Ativos",
            Self::Checking => "Verificando",
            Self::Error => "Com erro",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::All => "view-list-symbolic",
            Self::Downloading => "go-down-symbolic",
            Self::QueueDown | Self::QueueUp => "document-open-recent-symbolic",
            Self::Seeding => "go-up-symbolic",
            Self::Paused => "media-playback-pause-symbolic",
            Self::Complete => "object-select-symbolic",
            Self::Incomplete => "content-loading-symbolic",
            Self::Active => "network-transmit-receive-symbolic",
            Self::Checking => "view-refresh-symbolic",
            Self::Error => "dialog-warning-symbolic",
        }
    }

    pub fn matches(self, t: &Torrent) -> bool {
        use TorrentStatus as S;
        match self {
            Self::All => true,
            Self::Downloading => t.status == S::Downloading,
            Self::QueueDown => t.status == S::DownloadWait,
            Self::Seeding => t.status == S::Seeding,
            Self::QueueUp => t.status == S::SeedWait,
            Self::Paused => t.status == S::Stopped,
            Self::Complete => t.left_until_done == 0 && t.metadata_percent_complete >= 1.0,
            Self::Incomplete => t.left_until_done > 0 || t.metadata_percent_complete < 1.0,
            Self::Active => {
                t.is_active() || t.peers_sending_to_us > 0 || t.peers_getting_from_us > 0
            }
            Self::Checking => matches!(t.status, S::Checking | S::CheckWait),
            Self::Error => t.has_error(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewFilter {
    State(StateFilter),
    Tracker(String),
    Dir(String),
}

impl Default for ViewFilter {
    fn default() -> Self {
        Self::State(StateFilter::All)
    }
}

impl ViewFilter {
    pub fn matches(&self, t: &Torrent) -> bool {
        match self {
            Self::State(s) => s.matches(t),
            Self::Tracker(h) => tracker_hosts(t).iter().any(|x| x == h),
            Self::Dir(d) => normalize_dir(&t.download_dir) == *d,
        }
    }
}

pub fn normalize_dir(d: &str) -> String {
    let trimmed = d.trim_end_matches('/');
    if trimmed.is_empty() { d.to_string() } else { trimmed.to_string() }
}

/// Extrai o host de uma URL de anúncio ("udp://tracker.x.org:1337/announce" → "tracker.x.org").
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if authority.starts_with('[') {
        authority.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or(authority).to_string()
    };
    host.to_lowercase()
}

pub fn tracker_hosts(t: &Torrent) -> Vec<String> {
    let mut hosts: Vec<String> = t.tracker_stats.iter().map(|s| host_of(&s.announce)).collect();
    hosts.sort();
    hosts.dedup();
    hosts.retain(|h| !h.is_empty());
    hosts
}

pub fn first_tracker(t: &Torrent) -> String {
    t.tracker_stats.first().map(|s| host_of(&s.announce)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::host_of;

    #[test]
    fn hosts() {
        assert_eq!(host_of("udp://tracker.opentrackr.org:1337/announce"), "tracker.opentrackr.org");
        assert_eq!(host_of("https://user:pw@Example.com/a"), "example.com");
        assert_eq!(host_of("http://[::1]:80/announce"), "[::1]");
    }
}

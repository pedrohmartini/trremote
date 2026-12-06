//! Painel de detalhes do torrent selecionado: Geral, Arquivos, Peers e Trackers.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::json;
use trremote::rpc::{self, Client, Ids, Peer, Torrent, TrackerStat, all_fields};

use crate::columns::{progress, status_text};
use crate::files::{FileChange, FilesTab};
use crate::format;
use crate::graph::SpeedGraph;
use crate::runtime::spawn;
use crate::table::{Column, Kind, Table, no_fraction};

// ---------------------------------------------------------------- Geral

const GRID_FIELDS: [[(&str, &str); 3]; 5] = [
    [("size", "Tamanho"), ("rate-down", "Vel. download"), ("completed", "Concluído")],
    [("eta", "Tempo restante"), ("rate-up", "Vel. upload"), ("downloaded", "Baixado")],
    [("seeders", "Seeders"), ("ratio", "Proporção"), ("uploaded", "Enviado")],
    [("leechers", "Leechers"), ("ratio-limit", "Limite de proporção"), ("corrupted", "Corrompido")],
    [("status", "Status"), ("priority", "Prioridade"), ("done-date", "Concluído em")],
];

const WIDE_FIELDS: [(&str, &str); 7] = [
    ("location", "Local"),
    ("added", "Adicionado em"),
    ("created", "Criado"),
    ("pieces", "Peças"),
    ("hash", "Hash"),
    ("comment", "Comentário"),
    ("error", "Erro"),
];

struct GeneralTab {
    widget: gtk::ScrolledWindow,
    name: gtk::Label,
    values: HashMap<&'static str, gtk::Label>,
    keys: HashMap<&'static str, gtk::Label>,
}

fn key_label(text: &str) -> gtk::Label {
    let l = gtk::Label::builder().label(text).xalign(1.0).yalign(0.0).build();
    l.add_css_class("dim-label");
    l
}

fn value_label() -> gtk::Label {
    gtk::Label::builder()
        .xalign(0.0)
        .yalign(0.0)
        .selectable(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .hexpand(true)
        .build()
}

impl GeneralTab {
    fn new() -> Self {
        let grid = gtk::Grid::builder()
            .row_spacing(6)
            .column_spacing(12)
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(18)
            .margin_end(18)
            .build();
        let name = value_label();
        name.add_css_class("title-4");
        grid.attach(&name, 0, 0, 6, 1);

        let mut values = HashMap::new();
        let mut keys = HashMap::new();
        for (r, row) in GRID_FIELDS.iter().enumerate() {
            for (c, (id, title)) in row.iter().enumerate() {
                let k = key_label(title);
                let v = value_label();
                v.add_css_class("numeric");
                grid.attach(&k, (c * 2) as i32, (r + 1) as i32, 1, 1);
                grid.attach(&v, (c * 2 + 1) as i32, (r + 1) as i32, 1, 1);
                values.insert(*id, v);
                keys.insert(*id, k);
            }
        }
        let base = GRID_FIELDS.len() as i32 + 1;
        let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
        sep.set_margin_top(6);
        sep.set_margin_bottom(6);
        grid.attach(&sep, 0, base, 6, 1);
        for (i, (id, title)) in WIDE_FIELDS.iter().enumerate() {
            let k = key_label(title);
            let v = value_label();
            grid.attach(&k, 0, base + 1 + i as i32, 1, 1);
            grid.attach(&v, 1, base + 1 + i as i32, 5, 1);
            values.insert(*id, v);
            keys.insert(*id, k);
        }
        values["error"].add_css_class("error");

        let widget = gtk::ScrolledWindow::builder()
            .child(&grid)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        Self { widget, name, values, keys }
    }

    fn set(&self, id: &str, text: String) {
        let visible = !text.is_empty() || !matches!(id, "comment" | "error" | "created");
        self.values[id].set_text(&text);
        self.values[id].set_visible(visible);
        self.keys[id].set_visible(visible);
    }

    fn update(&self, t: &Torrent) {
        let privacy = if t.is_private { "Privado" } else { "Público" };
        self.name.set_text(&format!("{}  ({privacy})", t.name));

        let seeds = t.tracker_stats.iter().map(|s| s.seeder_count).max().unwrap_or(-1);
        let leech = t.tracker_stats.iter().map(|s| s.leecher_count).max().unwrap_or(-1);
        let count = |n: i64| if n < 0 { "—".to_string() } else { n.to_string() };

        self.set("size", format::size(t.total_size));
        self.set("rate-down", format::speed_always(t.rate_download));
        self.set(
            "completed",
            format!(
                "{} ({} de {})",
                format::percent(progress(t)),
                format::size(t.size_when_done - t.left_until_done),
                format::size(t.size_when_done)
            ),
        );
        self.set("eta", if t.eta < 0 { "—".into() } else { format::eta(t.eta) });
        self.set("rate-up", format::speed_always(t.rate_upload));
        self.set("downloaded", format::size(t.downloaded_ever));
        self.set(
            "seeders",
            format!("{} ({} conectados enviando)", count(seeds), t.peers_sending_to_us),
        );
        self.set("ratio", match format::ratio(t.upload_ratio) {
            s if s.is_empty() => "—".into(),
            s => s,
        });
        self.set("uploaded", format::size(t.uploaded_ever));
        self.set(
            "leechers",
            format!("{} ({} conectados recebendo)", count(leech), t.peers_getting_from_us),
        );
        self.set("ratio-limit", match t.seed_ratio_mode {
            1 => format::ratio(t.seed_ratio_limit),
            2 => "Ilimitado".into(),
            _ => "Padrão do servidor".into(),
        });
        self.set("corrupted", format::size(t.corrupt_ever));
        self.set("status", status_text(t));
        self.set("priority", match t.bandwidth_priority {
            p if p < 0 => "Baixa".into(),
            0 => "Normal".into(),
            _ => "Alta".into(),
        });
        self.set("done-date", match format::date(t.done_date) {
            s if s.is_empty() => "—".into(),
            s => s,
        });

        self.set("location", t.download_dir.clone());
        self.set("added", format::date(t.added_date));
        let created = match (t.creator.is_empty(), format::date(t.date_created)) {
            (true, d) => d,
            (false, d) if d.is_empty() => format!("por {}", t.creator),
            (false, d) => format!("{d} por {}", t.creator),
        };
        self.set("created", created);
        self.set(
            "pieces",
            if t.piece_count > 0 {
                format!("{} × {}", t.piece_count, format::size(t.piece_size))
            } else {
                "—".into()
            },
        );
        self.set("hash", t.hash_string.clone());
        self.set("comment", t.comment.clone());
        self.set("error", if t.has_error() { t.error_string.clone() } else { String::new() });
    }
}

// ---------------------------------------------------------------- Peers

pub struct PeerRow {
    peer: Peer,
    host: String,
}

fn peer_key(p: &PeerRow) -> String {
    format!("{}:{}", p.peer.address, p.peer.port)
}

static PEER_COLUMNS: &[Column<PeerRow>] = &[
    Column { title: "IP", width: 260, expand: false, kind: Kind::Text,
        text: |p| p.peer.address.clone(), cmp: |a, b| a.peer.address.cmp(&b.peer.address),
        fraction: no_fraction },
    Column { title: "Host", width: 220, expand: true, kind: Kind::Text,
        text: |p| p.host.clone(), cmp: |a, b| a.host.cmp(&b.host), fraction: no_fraction },
    Column { title: "Vel. download", width: 110, expand: false, kind: Kind::Number,
        text: |p| format::speed(p.peer.rate_to_client),
        cmp: |a, b| a.peer.rate_to_client.cmp(&b.peer.rate_to_client), fraction: no_fraction },
    Column { title: "Vel. upload", width: 110, expand: false, kind: Kind::Number,
        text: |p| format::speed(p.peer.rate_to_peer),
        cmp: |a, b| a.peer.rate_to_peer.cmp(&b.peer.rate_to_peer), fraction: no_fraction },
    Column { title: "Progresso", width: 150, expand: false, kind: Kind::Progress,
        text: |p| format::percent(p.peer.progress),
        cmp: |a, b| a.peer.progress.total_cmp(&b.peer.progress), fraction: |p| p.peer.progress },
    Column { title: "Flags", width: 80, expand: false, kind: Kind::Text,
        text: |p| p.peer.flag_str.clone(), cmp: |a, b| a.peer.flag_str.cmp(&b.peer.flag_str),
        fraction: no_fraction },
    Column { title: "Cliente", width: 180, expand: false, kind: Kind::Text,
        text: |p| p.peer.client_name.clone(), cmp: |a, b| a.peer.client_name.cmp(&b.peer.client_name),
        fraction: no_fraction },
];

// ---------------------------------------------------------------- Trackers

fn tracker_key(t: &TrackerStat) -> String {
    t.id.to_string()
}

fn count_or_dash(n: i64) -> String {
    if n < 0 { "—".into() } else { n.to_string() }
}

static TRACKER_COLUMNS: &[Column<TrackerStat>] = &[
    Column { title: "Camada", width: 70, expand: false, kind: Kind::Number,
        text: |t| (t.tier + 1).to_string(), cmp: |a, b| (a.tier, a.id).cmp(&(b.tier, b.id)),
        fraction: no_fraction },
    Column { title: "URL de anúncio", width: 280, expand: true, kind: Kind::Text,
        text: |t| t.announce.clone(), cmp: |a, b| a.announce.cmp(&b.announce), fraction: no_fraction },
    Column { title: "Peers", width: 70, expand: false, kind: Kind::Number,
        text: |t| count_or_dash(t.last_announce_peer_count),
        cmp: |a, b| a.last_announce_peer_count.cmp(&b.last_announce_peer_count), fraction: no_fraction },
    Column { title: "Seeders", width: 80, expand: false, kind: Kind::Number,
        text: |t| count_or_dash(t.seeder_count), cmp: |a, b| a.seeder_count.cmp(&b.seeder_count),
        fraction: no_fraction },
    Column { title: "Leechers", width: 80, expand: false, kind: Kind::Number,
        text: |t| count_or_dash(t.leecher_count), cmp: |a, b| a.leecher_count.cmp(&b.leecher_count),
        fraction: no_fraction },
    Column { title: "Downloads", width: 90, expand: false, kind: Kind::Number,
        text: |t| count_or_dash(t.download_count), cmp: |a, b| a.download_count.cmp(&b.download_count),
        fraction: no_fraction },
    Column { title: "Último anúncio", width: 130, expand: false, kind: Kind::Text,
        text: |t| format::date(t.last_announce_time),
        cmp: |a, b| a.last_announce_time.cmp(&b.last_announce_time), fraction: no_fraction },
    Column { title: "Resultado", width: 160, expand: false, kind: Kind::Text,
        text: |t| t.last_announce_result.clone(),
        cmp: |a, b| a.last_announce_result.cmp(&b.last_announce_result), fraction: no_fraction },
    Column { title: "Próximo anúncio", width: 130, expand: false, kind: Kind::Text,
        text: |t| format::date(t.next_announce_time),
        cmp: |a, b| a.next_announce_time.cmp(&b.next_announce_time), fraction: no_fraction },
    Column { title: "URL de scrape", width: 220, expand: false, kind: Kind::Text,
        text: |t| t.scrape.clone(), cmp: |a, b| a.scrape.cmp(&b.scrape), fraction: no_fraction },
    Column { title: "Último scrape", width: 130, expand: false, kind: Kind::Text,
        text: |t| format::date(t.last_scrape_time),
        cmp: |a, b| a.last_scrape_time.cmp(&b.last_scrape_time), fraction: no_fraction },
];

/// Lista de trackers no formato `trackerList` (camadas separadas por linha em branco).
fn tracker_list(trackers: &[TrackerStat]) -> String {
    let mut sorted: Vec<&TrackerStat> = trackers.iter().collect();
    sorted.sort_by_key(|t| (t.tier, t.id));
    let mut out = String::new();
    let mut last_tier = None;
    for t in sorted {
        if last_tier.is_some() && last_tier != Some(t.tier) {
            out.push('\n');
        }
        out.push_str(&t.announce);
        out.push('\n');
        last_tier = Some(t.tier);
    }
    out
}

// ---------------------------------------------------------------- Painel

pub struct DetailsInner {
    pub widget: gtk::Stack,
    pages: adw::ViewStack,
    client: RefCell<Arc<Client>>,
    empty: adw::StatusPage,
    general: GeneralTab,
    files: Rc<FilesTab>,
    peers: Rc<Table<PeerRow>>,
    trackers: Rc<Table<TrackerStat>>,
    graph: SpeedGraph,
    tracker_edit: gtk::Button,
    tracker_remove: gtk::Button,
    current: RefCell<Option<Torrent>>,
    selected_id: Cell<Option<i64>>,
    busy: Cell<bool>,
    pub rpc_version: Cell<i64>,
    hosts: RefCell<HashMap<String, String>>,
    resolving: RefCell<HashSet<String>>,
    toast: Box<dyn Fn(String)>,
    on_changed: Box<dyn Fn()>,
}

#[derive(Clone)]
pub struct Details(Rc<DetailsInner>);

impl std::ops::Deref for Details {
    type Target = DetailsInner;
    fn deref(&self) -> &DetailsInner {
        &self.0
    }
}

impl Details {
    /// `toast` mostra mensagens; `on_changed` é chamado após uma alteração no servidor.
    pub fn new(
        client: Arc<Client>,
        dialog_parent: &impl IsA<gtk::Widget>,
        toast: impl Fn(String) + 'static,
        on_changed: impl Fn() + 'static,
    ) -> Self {
        let general = GeneralTab::new();
        let files = FilesTab::new(false);
        files.set_dialog_parent(dialog_parent);
        let peers = Table::new(PEER_COLUMNS, peer_key);
        let trackers = Table::new(TRACKER_COLUMNS, tracker_key);

        // Botões da aba de trackers.
        let tracker_add = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Adicionar tracker").build();
        let tracker_edit = gtk::Button::builder().icon_name("document-edit-symbolic").tooltip_text("Editar URL").sensitive(false).build();
        let tracker_remove = gtk::Button::builder().icon_name("list-remove-symbolic").tooltip_text("Remover tracker").sensitive(false).build();
        let tracker_bar = gtk::Box::builder().spacing(6).margin_top(6).margin_bottom(6).margin_start(6).margin_end(6).build();
        tracker_bar.append(&tracker_add);
        tracker_bar.append(&tracker_edit);
        tracker_bar.append(&tracker_remove);
        let tracker_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        tracker_page.append(&trackers.widget);
        tracker_page.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        tracker_page.append(&tracker_bar);

        let stack = adw::ViewStack::new();
        stack.add_titled_with_icon(&general.widget, Some("general"), "Geral", "dialog-information-symbolic");
        stack.add_titled_with_icon(&files.widget, Some("files"), "Arquivos", "folder-symbolic");
        stack.add_titled_with_icon(&peers.widget, Some("peers"), "Peers", "system-users-symbolic");
        stack.add_titled_with_icon(&tracker_page, Some("trackers"), "Trackers", "network-server-symbolic");
        let graph = SpeedGraph::new();
        stack.add_titled_with_icon(&graph.widget, Some("speed"), "Velocidade", "power-profile-performance-symbolic");
        // ViewSwitcher (e não InlineViewSwitcher) para funcionar na libadwaita 1.5 do Ubuntu 24.04.
        let switcher = adw::ViewSwitcher::builder()
            .stack(&stack)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .halign(gtk::Align::Center)
            .margin_top(4)
            .margin_bottom(4)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&switcher);
        content.append(&stack);

        let empty = adw::StatusPage::builder()
            .icon_name("view-list-symbolic")
            .title("Nenhum torrent selecionado")
            .description("Selecione um torrent para ver os detalhes.")
            .build();
        empty.add_css_class("compact");

        let widget = gtk::Stack::new();
        widget.add_named(&empty, Some("empty"));
        widget.add_named(&content, Some("content"));
        widget.set_visible_child_name("empty");

        let this = Details(Rc::new(DetailsInner {
            widget,
            pages: stack.clone(),
            client: RefCell::new(client),
            empty,
            general,
            files,
            peers,
            trackers,
            graph,
            tracker_edit: tracker_edit.clone(),
            tracker_remove: tracker_remove.clone(),
            current: RefCell::default(),
            selected_id: Cell::new(None),
            busy: Cell::new(false),
            rpc_version: Cell::new(0),
            hosts: RefCell::default(),
            resolving: RefCell::default(),
            toast: Box::new(toast),
            on_changed: Box::new(on_changed),
        }));

        let weak = Rc::downgrade(&this.0);
        this.files.connect_change(move |c| {
            if let Some(inner) = weak.upgrade() {
                Details(inner).apply_file_change(c);
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.trackers.selection.connect_selection_changed(move |_, _, _| {
            if let Some(inner) = weak.upgrade() {
                let n = inner.trackers.selected().len();
                inner.tracker_edit.set_sensitive(n == 1);
                inner.tracker_remove.set_sensitive(n > 0);
            }
        });
        let weak = Rc::downgrade(&this.0);
        tracker_add.connect_clicked(move |b| {
            if let Some(inner) = weak.upgrade() {
                Details(inner).edit_tracker(b, None);
            }
        });
        let weak = Rc::downgrade(&this.0);
        tracker_edit.connect_clicked(move |b| {
            if let Some(inner) = weak.upgrade() {
                let sel = inner.trackers.selected();
                if let [t] = sel.as_slice() {
                    let t = (**t).clone();
                    Details(inner).edit_tracker(b, Some(t));
                }
            }
        });
        let weak = Rc::downgrade(&this.0);
        tracker_remove.connect_clicked(move |_| {
            if let Some(inner) = weak.upgrade() {
                Details(inner).remove_trackers();
            }
        });
        this
    }

    pub fn set_client(&self, client: Arc<Client>) {
        *self.client.borrow_mut() = client;
        self.set_selection(&[]);
        self.hosts.borrow_mut().clear();
    }

    pub fn current_page(&self) -> String {
        self.pages.visible_child_name().map(|s| s.to_string()).unwrap_or_default()
    }

    pub fn show_page(&self, name: &str) {
        self.pages.set_visible_child_name(name);
    }

    /// Chamado quando a seleção da lista principal muda.
    pub fn set_selection(&self, ids: &[i64]) {
        match ids {
            [id] => {
                if self.selected_id.get() != Some(*id) {
                    self.selected_id.set(Some(*id));
                    self.current.replace(None);
                    self.files.clear();
                    self.graph.clear();
                    self.peers.clear();
                    self.trackers.clear();
                    self.refresh();
                }
            }
            _ => {
                self.selected_id.set(None);
                self.current.replace(None);
                self.widget.set_visible_child_name("empty");
                if ids.is_empty() {
                    self.empty.set_title("Nenhum torrent selecionado");
                    self.empty.set_description(Some("Selecione um torrent para ver os detalhes."));
                } else {
                    self.empty.set_title(&format!("{} torrents selecionados", ids.len()));
                    self.empty.set_description(Some("Selecione só um para ver os detalhes."));
                }
            }
        }
    }

    pub fn refresh(&self) {
        let Some(id) = self.selected_id.get() else { return };
        if self.busy.get() || !self.widget.is_mapped() {
            return;
        }
        self.busy.set(true);
        let c = self.client.borrow().clone();
        let this = self.clone();
        spawn(
            async move { c.torrent_get(&Ids::List(vec![id]), &all_fields()).await },
            move |res| {
                this.busy.set(false);
                // A seleção pode ter mudado enquanto esperávamos.
                if this.selected_id.get() != Some(id) {
                    return;
                }
                match res {
                    Ok(r) => match r.torrents.into_iter().next() {
                        Some(t) => this.apply(t),
                        None => this.set_selection(&[]),
                    },
                    Err(e) => (this.toast)(e.to_string()),
                }
            },
        );
    }

    fn apply(&self, t: Torrent) {
        self.widget.set_visible_child_name("content");
        self.general.update(&t);
        self.graph.push(t.rate_download, t.rate_upload);
        self.files.update(t.id, &t.files, &t.file_stats);

        let mut to_resolve = Vec::new();
        let rows: Vec<PeerRow> = {
            let hosts = self.hosts.borrow();
            t.peers
                .iter()
                .map(|p| {
                    let host = hosts.get(&p.address).cloned();
                    if host.is_none() && !self.resolving.borrow().contains(&p.address) {
                        to_resolve.push(p.address.clone());
                    }
                    PeerRow { peer: p.clone(), host: host.unwrap_or_default() }
                })
                .collect()
        };
        self.peers.set_rows(rows);
        for addr in to_resolve {
            self.resolve_host(addr);
        }

        self.trackers.set_rows(t.tracker_stats.clone());
        self.current.replace(Some(t));
    }

    /// Resolve o nome do host de um peer (DNS reverso), em segundo plano.
    fn resolve_host(&self, addr: String) {
        let Some(inet) = gio::InetAddress::from_string(&addr) else { return };
        self.resolving.borrow_mut().insert(addr.clone());
        let weak = Rc::downgrade(&self.0);
        glib::spawn_future_local(async move {
            let name = gio::Resolver::default()
                .lookup_by_address_future(&inet)
                .await
                .map(|s| s.to_string())
                .unwrap_or_default();
            if let Some(inner) = weak.upgrade() {
                inner.hosts.borrow_mut().insert(addr.clone(), name);
                inner.resolving.borrow_mut().remove(&addr);
            }
        });
    }

    fn run(&self, fut: impl std::future::Future<Output = Result<(), rpc::Error>> + Send + 'static) {
        let this = self.clone();
        spawn(fut, move |res| {
            if let Err(e) = res {
                (this.toast)(e.to_string());
            }
            this.refresh();
            (this.on_changed)();
        });
    }

    fn apply_file_change(&self, change: FileChange) {
        let Some(id) = self.selected_id.get() else { return };
        let c = self.client.borrow().clone();
        let ids = Ids::List(vec![id]);
        match change {
            FileChange::Wanted(files, _) if files.is_empty() => {}
            FileChange::Priority(files, _) if files.is_empty() => {}
            FileChange::Wanted(files, wanted) => {
                let key = if wanted { "files-wanted" } else { "files-unwanted" };
                self.run(async move { c.torrent_set(&ids, json!({ key: files })).await });
            }
            FileChange::Priority(files, p) => {
                let key = match p {
                    1 => "priority-high",
                    0 => "priority-normal",
                    _ => "priority-low",
                };
                self.run(async move { c.torrent_set(&ids, json!({ key: files })).await });
            }
            FileChange::Rename { path, name } => {
                self.run(async move { c.torrent_rename_path(id, &path, &name).await });
            }
        }
    }

    fn edit_tracker(&self, anchor: &gtk::Button, existing: Option<TrackerStat>) {
        let Some(id) = self.selected_id.get() else { return };
        let entry = gtk::Entry::builder()
            .placeholder_text("udp://tracker.exemplo.org:1337/announce")
            .text(existing.as_ref().map(|t| t.announce.as_str()).unwrap_or(""))
            .activates_default(true)
            .hexpand(true)
            .build();
        let (heading, ok) = if existing.is_some() {
            ("Editar tracker", "Salvar")
        } else {
            ("Adicionar tracker", "Adicionar")
        };
        let dialog = adw::AlertDialog::new(Some(heading), Some("URL de anúncio do tracker"));
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[("cancel", "Cancelar"), ("ok", ok)]);
        dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("ok"));
        dialog.set_close_response("cancel");

        let this = self.clone();
        let anchor = anchor.clone();
        glib::spawn_future_local(async move {
            if dialog.choose_future(Some(&anchor)).await != "ok" {
                return;
            }
            let url = entry.text().trim().to_string();
            if url.is_empty() {
                return;
            }
            let trackers = this.current.borrow().as_ref().map(|t| t.tracker_stats.clone()).unwrap_or_default();
            let modern = this.rpc_version.get() >= 17;
            let args = match (&existing, modern) {
                (Some(old), true) => {
                    let mut list = trackers.clone();
                    if let Some(t) = list.iter_mut().find(|t| t.id == old.id) {
                        t.announce = url;
                    }
                    json!({ "trackerList": tracker_list(&list) })
                }
                (None, true) => {
                    let mut list = tracker_list(&trackers);
                    if !list.is_empty() {
                        list.push('\n');
                    }
                    list.push_str(&url);
                    json!({ "trackerList": list })
                }
                (Some(old), false) => json!({ "trackerReplace": [old.id, url] }),
                (None, false) => json!({ "trackerAdd": [url] }),
            };
            let c = this.client.borrow().clone();
            this.run(async move { c.torrent_set(&Ids::List(vec![id]), args).await });
        });
    }

    fn remove_trackers(&self) {
        let Some(id) = self.selected_id.get() else { return };
        let selected: Vec<i64> = self.trackers.selected().iter().map(|t| t.id).collect();
        if selected.is_empty() {
            return;
        }
        let args = if self.rpc_version.get() >= 17 {
            let remaining: Vec<TrackerStat> = self
                .current
                .borrow()
                .as_ref()
                .map(|t| t.tracker_stats.iter().filter(|s| !selected.contains(&s.id)).cloned().collect())
                .unwrap_or_default();
            json!({ "trackerList": tracker_list(&remaining) })
        } else {
            json!({ "trackerRemove": selected })
        };
        let c = self.client.borrow().clone();
        self.run(async move { c.torrent_set(&Ids::List(vec![id]), args).await });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: i64, tier: i64, url: &str) -> TrackerStat {
        TrackerStat { id, tier, announce: url.into(), ..Default::default() }
    }

    #[test]
    fn tracker_list_groups_tiers() {
        let list = tracker_list(&[t(2, 1, "c"), t(0, 0, "a"), t(1, 0, "b")]);
        assert_eq!(list, "a\nb\n\nc\n");
    }
}

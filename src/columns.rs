//! Colunas da lista de torrents (as mesmas do transmission-remote-gtk).

use std::cmp::Ordering;

use gtk::glib;
use gtk::prelude::*;
use trremote::rpc::{PeersFrom, Torrent, TorrentStatus};

use crate::filters::first_tracker;
use crate::format;
use crate::torrent_object::TorrentObject;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Name,
    Progress,
    Text,
    Number,
}

pub struct ColumnDef {
    pub id: &'static str,
    pub title: &'static str,
    pub visible: bool,
    pub kind: CellKind,
    pub width: i32,
    pub text: fn(&Torrent) -> String,
    pub cmp: fn(&Torrent, &Torrent) -> Ordering,
}

// ---- valores derivados ----

pub fn progress(t: &Torrent) -> f64 {
    if matches!(t.status, TorrentStatus::Checking) {
        t.recheck_progress
    } else if t.metadata_percent_complete < 1.0 {
        t.metadata_percent_complete
    } else {
        t.percent_done
    }
}

pub fn status_text(t: &Torrent) -> String {
    if t.has_error() {
        return format!("Erro: {}", t.error_string);
    }
    match t.status {
        TorrentStatus::Checking => format!("Verificando ({})", format::percent(t.recheck_progress)),
        TorrentStatus::Downloading if t.metadata_percent_complete < 1.0 => {
            format!("Baixando metadados ({})", format::percent(t.metadata_percent_complete))
        }
        s => s.label().to_string(),
    }
}

pub fn status_icon(t: &Torrent) -> &'static str {
    if t.has_error() {
        return "dialog-warning-symbolic";
    }
    match t.status {
        TorrentStatus::Stopped => "media-playback-pause-symbolic",
        TorrentStatus::CheckWait | TorrentStatus::Checking => "view-refresh-symbolic",
        TorrentStatus::DownloadWait | TorrentStatus::SeedWait => "document-open-recent-symbolic",
        TorrentStatus::Downloading => "go-down-symbolic",
        TorrentStatus::Seeding => "go-up-symbolic",
    }
}

fn tracker_max(t: &Torrent, f: fn(&trremote::rpc::TrackerStat) -> i64) -> i64 {
    t.tracker_stats.iter().map(f).max().unwrap_or(-1)
}
fn seeds(t: &Torrent) -> i64 {
    tracker_max(t, |s| s.seeder_count)
}
fn leechers(t: &Torrent) -> i64 {
    tracker_max(t, |s| s.leecher_count)
}
fn downloads(t: &Torrent) -> i64 {
    tracker_max(t, |s| s.download_count)
}
fn pf(t: &Torrent) -> PeersFrom {
    t.peers_from.clone().unwrap_or_default()
}
fn priority(p: i64) -> String {
    match p {
        p if p < 0 => "Baixa".into(),
        0 => "Normal".into(),
        _ => "Alta".into(),
    }
}
fn ci(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase())
}

use CellKind::*;
const N: i32 = 90;

pub static COLUMNS: &[ColumnDef] = &[
    ColumnDef { id: "name", title: "Nome", visible: true, kind: Name, width: 380,
        text: |t| t.name.clone(), cmp: |a, b| ci(&a.name, &b.name) },
    ColumnDef { id: "size", title: "Tamanho", visible: true, kind: Number, width: N,
        text: |t| format::size(t.size_when_done), cmp: |a, b| a.size_when_done.cmp(&b.size_when_done) },
    ColumnDef { id: "done", title: "Concluído", visible: true, kind: Progress, width: 150,
        text: |t| format::percent(progress(t)), cmp: |a, b| progress(a).total_cmp(&progress(b)) },
    ColumnDef { id: "status", title: "Status", visible: true, kind: Text, width: 150,
        text: status_text, cmp: |a, b| ci(&status_text(a), &status_text(b)) },
    ColumnDef { id: "seeds", title: "Seeds", visible: true, kind: Number, width: 70,
        text: |t| format::count_gt_zero(seeds(t)), cmp: |a, b| seeds(a).cmp(&seeds(b)) },
    ColumnDef { id: "sending", title: "Enviando", visible: false, kind: Number, width: 80,
        text: |t| format::count_gt_zero(t.peers_sending_to_us),
        cmp: |a, b| a.peers_sending_to_us.cmp(&b.peers_sending_to_us) },
    ColumnDef { id: "leechers", title: "Leechers", visible: true, kind: Number, width: 80,
        text: |t| format::count_gt_zero(leechers(t)), cmp: |a, b| leechers(a).cmp(&leechers(b)) },
    ColumnDef { id: "downloads", title: "Downloads", visible: false, kind: Number, width: 90,
        text: |t| format::count_gt_zero(downloads(t)), cmp: |a, b| downloads(a).cmp(&downloads(b)) },
    ColumnDef { id: "connected-leechers", title: "Recebendo", visible: false, kind: Number, width: 90,
        text: |t| format::count_gt_zero(t.peers_getting_from_us),
        cmp: |a, b| a.peers_getting_from_us.cmp(&b.peers_getting_from_us) },
    ColumnDef { id: "connected-peers", title: "Conectados", visible: true, kind: Number, width: 90,
        text: |t| format::count_gt_zero(t.peers_connected),
        cmp: |a, b| a.peers_connected.cmp(&b.peers_connected) },
    ColumnDef { id: "from-pex", title: "Peers PEX", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_pex), cmp: |a, b| pf(a).from_pex.cmp(&pf(b).from_pex) },
    ColumnDef { id: "from-dht", title: "Peers DHT", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_dht), cmp: |a, b| pf(a).from_dht.cmp(&pf(b).from_dht) },
    ColumnDef { id: "from-trackers", title: "Peers de trackers", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_tracker),
        cmp: |a, b| pf(a).from_tracker.cmp(&pf(b).from_tracker) },
    ColumnDef { id: "from-ltep", title: "Peers LTEP", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_ltep), cmp: |a, b| pf(a).from_ltep.cmp(&pf(b).from_ltep) },
    ColumnDef { id: "from-resume", title: "Peers retomados", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_cache),
        cmp: |a, b| pf(a).from_cache.cmp(&pf(b).from_cache) },
    ColumnDef { id: "from-incoming", title: "Peers de entrada", visible: false, kind: Number, width: N,
        text: |t| format::count_gt_zero(pf(t).from_incoming),
        cmp: |a, b| pf(a).from_incoming.cmp(&pf(b).from_incoming) },
    ColumnDef { id: "peer-sources", title: "Peers T/I/E/H/X/L/R", visible: false, kind: Text, width: 150,
        text: |t| {
            let p = pf(t);
            format!("{}/{}/{}/{}/{}/{}/{}", p.from_tracker, p.from_incoming, p.from_ltep,
                p.from_dht, p.from_pex, p.from_lpd, p.from_cache)
        },
        cmp: |a, b| a.peers_connected.cmp(&b.peers_connected) },
    ColumnDef { id: "down-speed", title: "Vel. download", visible: true, kind: Number, width: 110,
        text: |t| format::speed(t.rate_download), cmp: |a, b| a.rate_download.cmp(&b.rate_download) },
    ColumnDef { id: "up-speed", title: "Vel. upload", visible: true, kind: Number, width: 110,
        text: |t| format::speed(t.rate_upload), cmp: |a, b| a.rate_upload.cmp(&b.rate_upload) },
    ColumnDef { id: "eta", title: "Tempo restante", visible: true, kind: Number, width: 110,
        text: |t| format::eta(t.eta),
        // Desconhecido (negativo) vai para o fim.
        cmp: |a, b| (a.eta < 0, a.eta).cmp(&(b.eta < 0, b.eta)) },
    ColumnDef { id: "uploaded", title: "Enviado", visible: true, kind: Number, width: N,
        text: |t| format::size(t.uploaded_ever), cmp: |a, b| a.uploaded_ever.cmp(&b.uploaded_ever) },
    ColumnDef { id: "downloaded", title: "Baixado", visible: true, kind: Number, width: N,
        text: |t| format::size(t.downloaded_ever), cmp: |a, b| a.downloaded_ever.cmp(&b.downloaded_ever) },
    ColumnDef { id: "ratio", title: "Proporção", visible: true, kind: Number, width: 80,
        text: |t| format::ratio(t.upload_ratio), cmp: |a, b| a.upload_ratio.total_cmp(&b.upload_ratio) },
    ColumnDef { id: "added", title: "Adicionado", visible: true, kind: Text, width: 130,
        text: |t| format::date(t.added_date), cmp: |a, b| a.added_date.cmp(&b.added_date) },
    ColumnDef { id: "first-tracker", title: "Primeiro tracker", visible: false, kind: Text, width: 160,
        text: first_tracker, cmp: |a, b| first_tracker(a).cmp(&first_tracker(b)) },
    ColumnDef { id: "download-dir", title: "Local", visible: false, kind: Text, width: 200,
        text: |t| t.download_dir.clone(), cmp: |a, b| a.download_dir.cmp(&b.download_dir) },
    ColumnDef { id: "id", title: "ID", visible: false, kind: Number, width: 60,
        text: |t| t.id.to_string(), cmp: |a, b| a.id.cmp(&b.id) },
    ColumnDef { id: "priority", title: "Prioridade", visible: false, kind: Text, width: 90,
        text: |t| priority(t.bandwidth_priority),
        cmp: |a, b| a.bandwidth_priority.cmp(&b.bandwidth_priority) },
    ColumnDef { id: "queue-position", title: "Posição na fila", visible: false, kind: Number, width: 110,
        text: |t| if t.queue_position >= 0 { t.queue_position.to_string() } else { String::new() },
        cmp: |a, b| a.queue_position.cmp(&b.queue_position) },
    ColumnDef { id: "done-date", title: "Concluído em", visible: false, kind: Text, width: 130,
        text: |t| format::date(t.done_date), cmp: |a, b| a.done_date.cmp(&b.done_date) },
    ColumnDef { id: "last-active", title: "Última atividade", visible: false, kind: Text, width: 130,
        text: |t| format::date(t.activity_date), cmp: |a, b| a.activity_date.cmp(&b.activity_date) },
];

// ---- widgets ----

const HANDLER_KEY: &str = "trr-updated-handler";

fn make_widget(def: &ColumnDef) -> gtk::Widget {
    match def.kind {
        Name => {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            b.append(&gtk::Image::new());
            b.append(
                &gtk::Label::builder()
                    .xalign(0.0)
                    .hexpand(true)
                    .ellipsize(gtk::pango::EllipsizeMode::End)
                    .build(),
            );
            b.upcast()
        }
        Progress => {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let bar = gtk::ProgressBar::builder().hexpand(true).valign(gtk::Align::Center).build();
            bar.add_css_class("cell-progress");
            b.append(&bar);
            let l = gtk::Label::builder().xalign(1.0).width_chars(6).build();
            l.add_css_class("numeric");
            l.add_css_class("caption");
            b.append(&l);
            b.upcast()
        }
        Text => gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build()
            .upcast(),
        Number => {
            let l = gtk::Label::builder().xalign(1.0).build();
            l.add_css_class("numeric");
            l.upcast()
        }
    }
}

fn render(def: &ColumnDef, widget: &gtk::Widget, t: &Torrent) {
    match def.kind {
        Name => {
            let image = widget.first_child().and_downcast::<gtk::Image>().unwrap();
            let label = image.next_sibling().and_downcast::<gtk::Label>().unwrap();
            image.set_icon_name(Some(status_icon(t)));
            label.set_text(&t.name);
            if t.has_error() {
                label.add_css_class("error");
            } else {
                label.remove_css_class("error");
            }
            widget.set_tooltip_text(Some(&t.name));
        }
        Progress => {
            let bar = widget.first_child().and_downcast::<gtk::ProgressBar>().unwrap();
            let label = bar.next_sibling().and_downcast::<gtk::Label>().unwrap();
            bar.set_fraction(progress(t).clamp(0.0, 1.0));
            label.set_text(&(def.text)(t));
        }
        Text | Number => {
            let label = widget.downcast_ref::<gtk::Label>().unwrap();
            let text = (def.text)(t);
            if def.kind == Text {
                label.set_tooltip_text(Some(&text));
            }
            label.set_text(&text);
        }
    }
}

/// Clique direito numa linha não selecionada passa a selecioná-la
/// (o menu de contexto em si é aberto pela janela).
fn select_on_right_click(widget: &impl IsA<gtk::Widget>, item: &gtk::ListItem, selection: &gtk::MultiSelection) {
    let gesture = gtk::GestureClick::builder().button(3).build();
    let weak = item.downgrade();
    let selection = selection.clone();
    gesture.connect_pressed(move |_, _, _, _| {
        if let Some(item) = weak.upgrade() {
            if !item.is_selected() {
                selection.select_item(item.position(), true);
            }
        }
    });
    widget.add_controller(gesture);
}

/// Coluna vazia, sempre no fim, que ocupa a sobra de largura. Sem ela a borda
/// direita da última coluna fica presa à borda da janela e não dá para arrastá-la.
fn append_filler(view: &gtk::ColumnView, selection: &gtk::MultiSelection) {
    let factory = gtk::SignalListItemFactory::new();
    let selection = selection.clone();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        select_on_right_click(&widget, item, &selection);
        item.set_child(Some(&widget));
    });
    let filler = gtk::ColumnViewColumn::new(None, Some(factory));
    // Largura mínima: sobra onde pegar a borda mesmo com rolagem horizontal.
    filler.set_fixed_width(24);
    filler.set_expand(true);
    view.append_column(&filler);

    // Se o usuário arrastar uma coluna para depois dela, ela volta para o fim.
    let weak = view.downgrade();
    view.columns().connect_items_changed(move |_, _, _, _| {
        let (weak, filler) = (weak.clone(), filler.clone());
        glib::idle_add_local_once(move || {
            let Some(view) = weak.upgrade() else { return };
            let columns = view.columns();
            let last = columns.n_items().saturating_sub(1);
            if columns.item(last).and_downcast::<gtk::ColumnViewColumn>().as_ref() != Some(&filler) {
                view.insert_column(last, &filler);
            }
        });
    });
}

/// Cria e adiciona todas as colunas na `ColumnView`.
pub fn build(
    view: &gtk::ColumnView,
    selection: &gtk::MultiSelection,
) -> Vec<(&'static ColumnDef, gtk::ColumnViewColumn)> {
    let columns = COLUMNS
        .iter()
        .map(|def| {
            let factory = gtk::SignalListItemFactory::new();

            let sel = selection.clone();
            factory.connect_setup(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let widget = make_widget(def);
                select_on_right_click(&widget, item, &sel);
                item.set_child(Some(&widget));
            });

            factory.connect_bind(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let obj = item.item().and_downcast::<TorrentObject>().unwrap();
                let widget = item.child().unwrap();
                render(def, &widget, &obj.torrent());
                let handler = obj.connect_updated(move |o| render(def, &widget, &o.torrent()));
                unsafe { item.set_data(HANDLER_KEY, handler) };
            });

            factory.connect_unbind(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let handler = unsafe { item.steal_data::<glib::SignalHandlerId>(HANDLER_KEY) };
                if let (Some(obj), Some(h)) = (item.item().and_downcast::<TorrentObject>(), handler) {
                    obj.disconnect(h);
                }
            });

            let col = gtk::ColumnViewColumn::new(Some(def.title), Some(factory));
            col.set_id(Some(def.id));
            col.set_resizable(true);
            col.set_visible(def.visible);
            col.set_fixed_width(def.width);
            let cmp = def.cmp;
            col.set_sorter(Some(&gtk::CustomSorter::new(move |a, b| {
                let a = a.downcast_ref::<TorrentObject>().unwrap().torrent();
                let b = b.downcast_ref::<TorrentObject>().unwrap().torrent();
                cmp(&a, &b).into()
            })));
            view.append_column(&col);
            (def, col)
        })
        .collect();
    append_filler(view, selection);
    columns
}

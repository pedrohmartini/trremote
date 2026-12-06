//! Propriedades de um ou mais torrents (limites, semeadura, prioridade).

use adw::prelude::*;
use serde_json::{Map, Value, json};
use trremote::rpc::Ids;

use super::binder::{Binder, enable_with, group, page};
use crate::format;
use crate::runtime::spawn;
use crate::window::MainWindow;

const FIELDS: &[&str] = &[
    "id", "name", "totalSize", "downloadDir", "bandwidthPriority", "honorsSessionLimits",
    "downloadLimited", "downloadLimit", "uploadLimited", "uploadLimit", "seedRatioMode",
    "seedRatioLimit", "seedIdleMode", "seedIdleLimit", "peer-limit", "queuePosition",
];

fn w(x: &impl IsA<gtk::Widget>) -> gtk::Widget {
    x.clone().upcast()
}

fn build(win: &MainWindow, ids: Vec<i64>, first: Map<String, Value>) -> adw::PreferencesDialog {
    let b = Binder::new(first.clone());
    let title = if ids.len() == 1 {
        first.get("name").and_then(Value::as_str).unwrap_or("Torrent").to_string()
    } else {
        format!("Propriedades de {} torrents", ids.len())
    };
    let dialog = adw::PreferencesDialog::builder().title(&title).build();

    let mut groups = Vec::new();
    if ids.len() == 1 {
        let size = first.get("totalSize").and_then(Value::as_i64).unwrap_or(0);
        let dir = first.get("downloadDir").and_then(Value::as_str).unwrap_or("");
        let info = adw::PreferencesGroup::builder()
            .title(glib_escape(&title))
            .description(format!("{} · {}", format::size(size), dir))
            .build();
        groups.push(info);
    } else {
        groups.push(
            adw::PreferencesGroup::builder()
                .title(&title)
                .description("Os valores mostrados são os do primeiro torrent. Só o que você mudar será aplicado a todos.")
                .build(),
        );
    }

    let down_on = b.switch("Limitar download", None, "downloadLimited");
    let down = b.spin("Limite de download (kB/s)", "downloadLimit", 0.0, 1e7, 10.0, 0);
    enable_with(&down_on, &down);
    let up_on = b.switch("Limitar upload", None, "uploadLimited");
    let up = b.spin("Limite de upload (kB/s)", "uploadLimit", 0.0, 1e7, 10.0, 0);
    enable_with(&up_on, &up);
    groups.push(group("Banda", &[
        &w(&b.combo("Prioridade", "bandwidthPriority", &[
            (json!(1), "Alta"), (json!(0), "Normal"), (json!(-1), "Baixa"),
        ])),
        &w(&b.switch("Respeitar os limites globais", None, "honorsSessionLimits")),
        &w(&down_on), &w(&down), &w(&up_on), &w(&up),
    ]));

    let ratio_mode = b.combo("Proporção", "seedRatioMode", &[
        (json!(0), "Usar a configuração global"),
        (json!(1), "Parar ao atingir a proporção"),
        (json!(2), "Semear sem limite"),
    ]);
    let ratio = b.spin("Proporção limite", "seedRatioLimit", 0.0, 1000.0, 0.1, 2);
    ratio_mode.bind_property("selected", &ratio, "sensitive").transform_to(|_, s: u32| Some(s == 1)).sync_create().build();
    let idle_mode = b.combo("Inatividade", "seedIdleMode", &[
        (json!(0), "Usar a configuração global"),
        (json!(1), "Parar se ficar inativo"),
        (json!(2), "Semear sem limite"),
    ]);
    let idle = b.spin("Minutos inativo", "seedIdleLimit", 1.0, 1e6, 1.0, 0);
    idle_mode.bind_property("selected", &idle, "sensitive").transform_to(|_, s: u32| Some(s == 1)).sync_create().build();
    groups.push(group("Semeadura", &[&w(&ratio_mode), &w(&ratio), &w(&idle_mode), &w(&idle)]));

    let mut peer_rows = vec![w(&b.spin("Limite de peers", "peer-limit", 1.0, 65535.0, 1.0, 0))];
    if ids.len() == 1 {
        peer_rows.push(w(&b.spin("Posição na fila", "queuePosition", 0.0, 1e6, 1.0, 0)));
    }
    let refs: Vec<&gtk::Widget> = peer_rows.iter().collect();
    groups.push(group("Peers e fila", &refs));

    dialog.add(&page("Propriedades", "document-properties-symbolic", &groups));

    let win = win.clone();
    dialog.connect_closed(move |_| {
        let changes = b.changes();
        if changes.is_empty() {
            return;
        }
        let c = win.client();
        let ids = Ids::List(ids.clone());
        win.run(async move { c.torrent_set(&ids, Value::Object(changes)).await });
    });
    dialog
}

/// Títulos de PreferencesGroup aceitam markup; escapa nomes com "&" etc.
fn glib_escape(s: &str) -> String {
    gtk::glib::markup_escape_text(s).to_string()
}

pub fn show(win: &MainWindow) {
    let ids = win.selected_ids();
    if ids.is_empty() {
        return;
    }
    let c = win.client();
    let win = win.clone();
    let first = ids[0];
    spawn(
        async move { c.call::<Value>("torrent-get", json!({ "ids": [first], "fields": FIELDS })).await },
        move |res| {
            let torrent = res
                .ok()
                .and_then(|v| v["torrents"].get(0).cloned())
                .and_then(|t| t.as_object().cloned());
            match torrent {
                Some(map) => build(&win, ids, map).present(Some(&win.window())),
                None => win.toast("Não foi possível ler as propriedades do torrent"),
            }
        },
    );
}

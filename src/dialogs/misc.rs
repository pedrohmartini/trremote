//! Diálogos simples: remover, link magnet, mover, estatísticas e sobre.

use adw::prelude::*;
use gtk::glib;
use trremote::rpc::{AddSource, Ids, TransferStats};

use super::binder::folder_menu_button;
use crate::format;
use crate::runtime::spawn;
use crate::window::MainWindow;

pub fn confirm_remove(w: &MainWindow, delete_data: bool) {
    let ids = w.selected_ids();
    if ids.is_empty() {
        return;
    }
    let heading = match ids.len() {
        1 => "Remover o torrent?".to_string(),
        n => format!("Remover {n} torrents?"),
    };
    let body = if delete_data {
        "Os arquivos baixados também serão apagados do disco. Isso não pode ser desfeito."
    } else {
        "Os arquivos baixados serão mantidos no disco."
    };
    let dialog = adw::AlertDialog::new(Some(&heading), Some(body));
    dialog.add_responses(&[
        ("cancel", "Cancelar"),
        ("remove", if delete_data { "Remover e apagar" } else { "Remover" }),
    ]);
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");

    let w = w.clone();
    glib::spawn_future_local(async move {
        if dialog.choose_future(Some(&w.window())).await == "remove" {
            let c = w.client();
            w.run(async move { c.torrent_remove(&Ids::List(ids), delete_data).await });
        }
    });
}

pub fn add_url(w: &MainWindow) {
    let entry = gtk::Entry::builder()
        .placeholder_text("magnet:?xt=… ou https://…")
        .activates_default(true)
        .hexpand(true)
        .build();
    let dialog = adw::AlertDialog::new(
        Some("Adicionar link"),
        Some("Cole um link magnet ou a URL de um arquivo .torrent."),
    );
    dialog.set_extra_child(Some(&entry));
    dialog.add_responses(&[("cancel", "Cancelar"), ("add", "Adicionar")]);
    dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("add"));
    dialog.set_close_response("cancel");

    let w = w.clone();
    glib::spawn_future_local(async move {
        // Já preenche com o que estiver na área de transferência, se for um link.
        if let Ok(Some(text)) = w.window().clipboard().read_text_future().await {
            let text = text.trim();
            if text.starts_with("magnet:") || text.starts_with("http") {
                entry.set_text(text);
            }
        }
        if dialog.choose_future(Some(&w.window())).await == "add" {
            let url = entry.text().trim().to_string();
            if !url.is_empty() {
                w.add_source(AddSource::Url(url), None);
            }
        }
    });
}

pub fn move_data(w: &MainWindow) {
    let ids = w.selected_ids();
    if ids.is_empty() {
        return;
    }
    let current = w.torrent_dir(ids[0]).unwrap_or_default();
    let entry = gtk::Entry::builder().text(&current).activates_default(true).hexpand(true).build();
    let row = gtk::Box::builder().spacing(6).build();
    row.append(&entry);
    row.append(&folder_menu_button(&entry, &w.known_dirs()));
    let move_check = gtk::CheckButton::builder()
        .label("Mover os arquivos já baixados para a nova pasta")
        .active(true)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&row);
    content.append(&move_check);

    let heading = match ids.len() {
        1 => "Mover torrent".to_string(),
        n => format!("Mover {n} torrents"),
    };
    let dialog = adw::AlertDialog::new(Some(&heading), Some("Nova pasta no servidor"));
    dialog.set_extra_child(Some(&content));
    dialog.add_responses(&[("cancel", "Cancelar"), ("move", "Mover")]);
    dialog.set_response_appearance("move", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("move"));
    dialog.set_close_response("cancel");

    let w = w.clone();
    glib::spawn_future_local(async move {
        if dialog.choose_future(Some(&w.window())).await != "move" {
            return;
        }
        let dir = entry.text().trim().to_string();
        if dir.is_empty() {
            return;
        }
        let move_data = move_check.is_active();
        let c = w.client();
        w.run(async move { c.torrent_set_location(&Ids::List(ids), &dir, move_data).await });
    });
}

fn stats_group(title: &str, s: &TransferStats, show_sessions: bool) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    let ratio = if s.downloaded_bytes > 0 {
        format::ratio(s.uploaded_bytes as f64 / s.downloaded_bytes as f64)
    } else {
        "—".into()
    };
    let mut rows = vec![
        ("Enviado", format::size(s.uploaded_bytes)),
        ("Baixado", format::size(s.downloaded_bytes)),
        ("Proporção", ratio),
        ("Arquivos adicionados", s.files_added.to_string()),
        ("Tempo ativo", format::eta(s.seconds_active)),
    ];
    if show_sessions {
        rows.push(("Sessões", s.session_count.to_string()));
    }
    for (k, v) in rows {
        let row = adw::ActionRow::builder().title(k).build();
        let l = gtk::Label::new(Some(&v));
        l.add_css_class("dim-label");
        l.add_css_class("numeric");
        l.set_selectable(true);
        row.add_suffix(&l);
        g.add(&row);
    }
    g
}

pub fn stats(w: &MainWindow) {
    let c = w.client();
    let w = w.clone();
    spawn(async move { c.session_stats().await }, move |res| match res {
        Ok(st) => {
            let page = adw::PreferencesPage::new();
            if let Some(v) = w.server_version() {
                page.set_description(&format!("Transmission {v}"));
            }
            page.add(&stats_group("Esta sessão", &st.current, false));
            page.add(&stats_group("Total", &st.cumulative, true));
            let toolbar = adw::ToolbarView::new();
            toolbar.add_top_bar(&adw::HeaderBar::new());
            toolbar.set_content(Some(&page));
            let dialog = adw::Dialog::builder()
                .title("Estatísticas")
                .content_width(420)
                .content_height(620)
                .child(&toolbar)
                .build();
            dialog.present(Some(&w.window()));
        }
        Err(e) => w.toast(&e.to_string()),
    });
}

pub fn about(w: &MainWindow) {
    let server = w.server_version().map(|v| format!("Servidor: Transmission {v}")).unwrap_or_default();
    let about = adw::AboutDialog::builder()
        .application_name("TrRemote")
        .application_icon(crate::APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .comments(
            "Controle remoto para servidores Transmission, em Rust com GTK 4 e libadwaita.\n\n\
             Projeto não oficial, sem ligação com o Transmission nem com o transmission-remote-gtk.",
        )
        .license_type(gtk::License::Gpl20)
        .debug_info(server)
        .build();
    about.add_credit_section(
        Some("Inspirado em"),
        &["transmission-remote-gtk https://github.com/transmission-remote-gtk/transmission-remote-gtk"],
    );
    about.add_legal_section(
        "Projeto não oficial",
        None,
        gtk::License::Custom,
        Some(
            "O TrRemote não tem ligação com o projeto Transmission nem com o transmission-remote-gtk. \
             \"Transmission\" é usado só para indicar com qual servidor o programa conversa.",
        ),
    );
    about.present(Some(&w.window()));
}

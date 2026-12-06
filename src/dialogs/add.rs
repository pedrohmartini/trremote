//! Diálogo "Adicionar torrent": destino, prioridade, iniciar pausado e
//! escolha dos arquivos (para .torrent).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use trremote::rpc::{AddOptions, AddSource, FileStat, TorrentFile};
use trremote::torrent_file::parse_torrent;

use super::binder::folder_menu_button;
use crate::files::{FileChange, FilesTab};
use crate::format;
use crate::runtime::spawn;
use crate::settings;
use crate::window::MainWindow;

/// Nome legível de um link magnet (parâmetro `dn`), se houver.
pub fn magnet_name(url: &str) -> Option<String> {
    let query = url.strip_prefix("magnet:?")?;
    let dn = query.split('&').find_map(|kv| kv.strip_prefix("dn="))?;
    let bytes = dn.replace('+', " ").into_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

pub fn show(w: &MainWindow, source: AddSource, local_file: Option<gio::File>) {
    let meta = match &source {
        AddSource::Metainfo(bytes) => match parse_torrent(bytes) {
            Some(m) => Some(m),
            None => {
                w.toast("Este arquivo não é um .torrent válido");
                return;
            }
        },
        AddSource::Url(_) => None,
    };
    let title = match (&meta, &source) {
        (Some(m), _) => m.name.clone(),
        (None, AddSource::Url(u)) => magnet_name(u).unwrap_or_else(|| u.clone()),
        _ => String::new(),
    };
    let s = settings::get();

    // ---- Campos ----
    let info = adw::PreferencesGroup::builder().title(glib::markup_escape_text(&title).to_string()).build();
    if let Some(m) = &meta {
        let n = m.files.len();
        info.set_description(Some(&format!(
            "{} · {n} {}",
            format::size(m.total_size()),
            if n == 1 { "arquivo" } else { "arquivos" }
        )));
    }
    let dest = adw::EntryRow::builder().title("Pasta de destino").text(w.default_dir()).build();
    let free = gtk::Label::new(None);
    free.add_css_class("dim-label");
    free.add_css_class("caption");
    dest.add_suffix(&free);
    dest.add_suffix(&folder_menu_button(&dest, &w.known_dirs()));
    let priority = adw::ComboRow::builder()
        .title("Prioridade")
        .model(&gtk::StringList::new(&["Alta", "Normal", "Baixa"]))
        .selected(1)
        .build();
    let paused = adw::SwitchRow::builder().title("Adicionar pausado").active(s.add_start_paused).build();
    let delete_after = adw::SwitchRow::builder()
        .title("Mandar o arquivo .torrent para a lixeira depois")
        .active(s.delete_torrent_after_add)
        .visible(local_file.is_some())
        .build();
    info.add(&dest);
    info.add(&priority);
    info.add(&paused);
    info.add(&delete_after);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(12)
        .margin_bottom(18)
        .margin_start(18)
        .margin_end(18)
        .build();
    let clamp = adw::Clamp::builder().maximum_size(900).child(&content).build();
    content.append(&info);

    // ---- Arquivos ----
    let file_state: Option<(Rc<FilesTab>, Vec<TorrentFile>, Rc<RefCell<Vec<FileStat>>>)> = meta.as_ref().map(|m| {
        let files: Vec<TorrentFile> = m
            .files
            .iter()
            .map(|(name, length)| TorrentFile { name: name.clone(), length: *length, bytes_completed: 0 })
            .collect();
        let stats = Rc::new(RefCell::new(vec![
            FileStat { bytes_completed: 0, wanted: true, priority: 0 };
            files.len()
        ]));
        let tab = FilesTab::new(true);
        tab.update(0, &files, &stats.borrow());
        let weak = Rc::downgrade(&tab);
        let (f2, s2) = (files.clone(), stats.clone());
        tab.connect_change(move |change| {
            let Some(tab) = weak.upgrade() else { return };
            {
                let mut st = s2.borrow_mut();
                match change {
                    FileChange::Wanted(idx, want) => idx.iter().for_each(|&i| st[i as usize].wanted = want),
                    FileChange::Priority(idx, p) => idx.iter().for_each(|&i| st[i as usize].priority = p),
                    FileChange::Rename { .. } => {}
                }
            }
            tab.update(0, &f2, &s2.borrow());
        });
        let frame = gtk::Frame::builder().child(&tab.widget).vexpand(true).build();
        frame.set_size_request(-1, 280);
        content.append(&frame);
        (tab, files, stats)
    });

    // ---- Diálogo ----
    let cancel = gtk::Button::with_label("Cancelar");
    let add = gtk::Button::with_label("Adicionar");
    add.add_css_class("suggested-action");
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    header.pack_start(&cancel);
    header.pack_end(&add);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&gtk::ScrolledWindow::builder().child(&clamp).hscrollbar_policy(gtk::PolicyType::Never).build()));
    let dialog = adw::Dialog::builder()
        .title("Adicionar torrent")
        .content_width(780)
        .content_height(if meta.is_some() { 680 } else { 400 })
        .child(&toolbar)
        .default_widget(&add)
        .build();

    // Espaço livre no destino (consulta com um pequeno atraso enquanto digita).
    let pending: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    let update_free = {
        let (w, free, pending) = (w.clone(), free.clone(), pending.clone());
        move |dir: String| {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let (w, free, pending2) = (w.clone(), free.clone(), pending.clone());
            let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
                pending2.borrow_mut().take();
                let c = w.client();
                let free = free.clone();
                spawn(async move { c.free_space(&dir).await }, move |res| {
                    free.set_text(&match res {
                        Ok(n) => format!("{} livres", format::size(n)),
                        Err(_) => String::new(),
                    });
                });
            });
            *pending.borrow_mut() = Some(id);
        }
    };
    update_free(dest.text().to_string());
    dest.connect_changed(move |e| update_free(e.text().to_string()));

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }

    let parent = w.window();
    let source = Rc::new(RefCell::new(Some(source)));
    let w = w.clone();
    let dialog_ref = dialog.clone();
    add.connect_clicked(move |_| {
        let Some(source) = source.borrow_mut().take() else { return };
        let dir = dest.text().trim().to_string();
        let mut opts = AddOptions {
            download_dir: (!dir.is_empty()).then_some(dir),
            paused: paused.is_active(),
            bandwidth_priority: Some(match priority.selected() {
                0 => 1,
                2 => -1,
                _ => 0,
            }),
            ..Default::default()
        };
        if let Some((_, _, stats)) = &file_state {
            for (i, st) in stats.borrow().iter().enumerate() {
                let i = i as i64;
                if !st.wanted {
                    opts.files_unwanted.push(i);
                }
                match st.priority {
                    p if p > 0 => opts.priority_high.push(i),
                    p if p < 0 => opts.priority_low.push(i),
                    _ => {}
                }
            }
        }
        let trash = if delete_after.is_active() { local_file.clone() } else { None };
        w.add_with_options(source, opts, trash);
        dialog_ref.close();
    });

    dialog.present(Some(&parent));
}

#[cfg(test)]
mod tests {
    use super::magnet_name;

    #[test]
    fn magnet_names() {
        assert_eq!(
            magnet_name("magnet:?xt=urn:btih:abc&dn=Meu+Filme%20(2026)&tr=x").as_deref(),
            Some("Meu Filme (2026)")
        );
        assert_eq!(magnet_name("magnet:?xt=urn:btih:abc"), None);
        assert_eq!(magnet_name("https://x/y.torrent"), None);
        assert_eq!(magnet_name("magnet:?dn=a%2").as_deref(), Some("a%2"));
    }
}

//! Preferências do app: perfis de conexão, adicionar, notificações, bandeja,
//! atualização e exibição. As mudanças valem ao fechar a janela.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use super::binder::page;
use crate::settings::{self, Profile, Settings};
use crate::window::MainWindow;

type State = Rc<RefCell<Settings>>;

fn switch(state: &State, title: &str, subtitle: Option<&str>, get: fn(&Settings) -> bool, set: fn(&mut Settings, bool)) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder().title(title).active(get(&state.borrow())).build();
    if let Some(s) = subtitle {
        row.set_subtitle(s);
    }
    let state = state.clone();
    row.connect_active_notify(move |r| set(&mut state.borrow_mut(), r.is_active()));
    row
}

fn spin(state: &State, title: &str, min: f64, max: f64, get: fn(&Settings) -> u32, set: fn(&mut Settings, u32)) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(min, max, 1.0);
    row.set_title(title);
    row.set_value(get(&state.borrow()) as f64);
    let state = state.clone();
    row.connect_value_notify(move |r| set(&mut state.borrow_mut(), r.value() as u32));
    row
}

/// Linhas que editam o perfil selecionado.
struct ProfileRows {
    name: adw::EntryRow,
    host: adw::EntryRow,
    port: adw::SpinRow,
    path: adw::EntryRow,
    ssl: adw::SwitchRow,
    validate: adw::SwitchRow,
    user: adw::EntryRow,
    pass: adw::PasswordEntryRow,
    auto_connect: adw::SwitchRow,
    timeout: adw::SpinRow,
    dirs_group: adw::PreferencesGroup,
    dir_rows: RefCell<Vec<adw::ActionRow>>,
    loading: Cell<bool>,
}

fn connection_page(state: &State) -> adw::PreferencesPage {
    let names = gtk::StringList::new(&[]);
    for p in &state.borrow().profiles {
        names.append(&p.name);
    }
    let combo = adw::ComboRow::builder()
        .title("Perfil em uso")
        .model(&names)
        .selected(state.borrow().current_profile as u32)
        .build();
    let new_btn = gtk::Button::builder().icon_name("list-add-symbolic").tooltip_text("Novo perfil").valign(gtk::Align::Center).build();
    let del_btn = gtk::Button::builder().icon_name("user-trash-symbolic").tooltip_text("Remover perfil").valign(gtk::Align::Center).build();
    for b in [&new_btn, &del_btn] {
        b.add_css_class("flat");
    }
    let buttons = gtk::Box::builder().spacing(6).build();
    buttons.append(&new_btn);
    buttons.append(&del_btn);
    let profiles_group = adw::PreferencesGroup::builder()
        .title("Perfis")
        .description("Cada perfil é um servidor Transmission. O perfil em uso é conectado ao fechar esta janela.")
        .header_suffix(&buttons)
        .build();
    profiles_group.add(&combo);

    let port = adw::SpinRow::with_range(1.0, 65535.0, 1.0);
    port.set_title("Porta");
    let timeout = adw::SpinRow::with_range(1.0, 600.0, 1.0);
    timeout.set_title("Tempo limite (segundos)");
    let rows = Rc::new(ProfileRows {
        name: adw::EntryRow::builder().title("Nome").build(),
        host: adw::EntryRow::builder().title("Servidor").build(),
        port,
        path: adw::EntryRow::builder().title("Caminho da RPC").build(),
        ssl: adw::SwitchRow::builder().title("Usar HTTPS").build(),
        validate: adw::SwitchRow::builder().title("Validar o certificado").build(),
        user: adw::EntryRow::builder().title("Usuário").build(),
        pass: adw::PasswordEntryRow::builder().title("Senha").build(),
        auto_connect: adw::SwitchRow::builder().title("Conectar ao abrir").build(),
        timeout,
        dirs_group: adw::PreferencesGroup::builder()
            .title("Pastas de destino sugeridas")
            .description("Aparecem ao adicionar ou mover torrents, junto com as pastas já usadas.")
            .build(),
        dir_rows: RefCell::default(),
        loading: Cell::new(false),
    });
    rows.ssl.bind_property("active", &rows.validate, "sensitive").sync_create().build();

    let server_group = adw::PreferencesGroup::builder().title("Servidor").build();
    for r in [rows.name.upcast_ref::<gtk::Widget>(), rows.host.upcast_ref(), rows.port.upcast_ref(), rows.path.upcast_ref(), rows.ssl.upcast_ref(), rows.validate.upcast_ref()] {
        server_group.add(r);
    }
    let auth_group = adw::PreferencesGroup::builder().title("Autenticação").build();
    auth_group.add(&rows.user);
    auth_group.add(&rows.pass);
    let behavior_group = adw::PreferencesGroup::builder().title("Conexão").build();
    behavior_group.add(&rows.auto_connect);
    behavior_group.add(&rows.timeout);

    let new_dir = adw::EntryRow::builder().title("Adicionar pasta").show_apply_button(true).build();
    rows.dirs_group.add(&new_dir);

    let sel = {
        let combo = combo.clone();
        move || combo.selected() as usize
    };

    // Carrega o perfil selecionado nas linhas.
    let load: Rc<dyn Fn()> = {
        let (rows, state, sel, del_btn) = (rows.clone(), state.clone(), sel.clone(), del_btn.clone());
        let new_dir = new_dir.clone();
        Rc::new(move || {
            let st = state.borrow();
            let Some(p) = st.profiles.get(sel()) else { return };
            rows.loading.set(true);
            rows.name.set_text(&p.name);
            rows.host.set_text(&p.host);
            rows.port.set_value(p.port as f64);
            rows.path.set_text(&p.rpc_path);
            rows.ssl.set_active(p.ssl);
            rows.validate.set_active(p.validate_ssl);
            rows.user.set_text(&p.username);
            rows.pass.set_text(&p.password);
            rows.auto_connect.set_active(p.auto_connect);
            rows.timeout.set_value(p.timeout_secs as f64);
            for r in rows.dir_rows.borrow_mut().drain(..) {
                rows.dirs_group.remove(&r);
            }
            rows.dirs_group.remove(&new_dir);
            for d in &p.download_dirs {
                rows.dir_rows.borrow_mut().push(dir_row(&rows, &state, &sel, d));
            }
            rows.dirs_group.add(&new_dir);
            del_btn.set_sensitive(st.profiles.len() > 1);
            rows.loading.set(false);
        })
    };
    load();

    {
        let (state, load) = (state.clone(), load.clone());
        combo.connect_selected_notify(move |c| {
            state.borrow_mut().current_profile = c.selected() as usize;
            load();
        });
    }

    // Grava cada campo no perfil selecionado.
    fn on_edit(rows: &Rc<ProfileRows>, state: &State, sel: &(impl Fn() -> usize + Clone + 'static), f: impl Fn(&ProfileRows, &mut Profile) + 'static) -> impl Fn() + 'static {
        let (rows, state, sel) = (rows.clone(), state.clone(), sel.clone());
        move || {
            if rows.loading.get() {
                return;
            }
            if let Some(p) = state.borrow_mut().profiles.get_mut(sel()) {
                f(&rows, p);
            }
        }
    }
    {
        let names = names.clone();
        let combo = combo.clone();
        let save = on_edit(&rows, state, &sel, |r, p| p.name = r.name.text().to_string());
        let (rows2, sel2) = (rows.clone(), sel.clone());
        rows.name.connect_changed(move |e| {
            save();
            if rows2.loading.get() {
                return;
            }
            // Atualiza o nome no seletor sem disparar o recarregamento.
            let i = sel2();
            rows2.loading.set(true);
            names.splice(i as u32, 1, &[e.text().as_str()]);
            combo.set_selected(i as u32);
            rows2.loading.set(false);
        });
    }
    let f = on_edit(&rows, state, &sel, |r, p| p.host = r.host.text().trim().to_string());
    rows.host.connect_changed(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.port = r.port.value() as u16);
    rows.port.connect_value_notify(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.rpc_path = r.path.text().trim().to_string());
    rows.path.connect_changed(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.ssl = r.ssl.is_active());
    rows.ssl.connect_active_notify(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.validate_ssl = r.validate.is_active());
    rows.validate.connect_active_notify(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.username = r.user.text().to_string());
    rows.user.connect_changed(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.password = r.pass.text().to_string());
    rows.pass.connect_changed(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.auto_connect = r.auto_connect.is_active());
    rows.auto_connect.connect_active_notify(move |_| f());
    let f = on_edit(&rows, state, &sel, |r, p| p.timeout_secs = r.timeout.value() as u32);
    rows.timeout.connect_value_notify(move |_| f());

    {
        let (rows, state, sel) = (rows.clone(), state.clone(), sel.clone());
        new_dir.connect_apply(move |e| {
            let dir = e.text().trim().to_string();
            if dir.is_empty() {
                return;
            }
            let added = match state.borrow_mut().profiles.get_mut(sel()) {
                Some(p) if !p.download_dirs.contains(&dir) => {
                    p.download_dirs.push(dir.clone());
                    true
                }
                _ => false,
            };
            if added {
                rows.dirs_group.remove(e);
                rows.dir_rows.borrow_mut().push(dir_row(&rows, &state, &sel, &dir));
                rows.dirs_group.add(e);
            }
            e.set_text("");
        });
    }

    {
        let (state, names, combo) = (state.clone(), names.clone(), combo.clone());
        new_btn.connect_clicked(move |_| {
            let n = {
                let mut st = state.borrow_mut();
                st.profiles.push(Profile { name: "Novo servidor".into(), ..Profile::default() });
                st.profiles.len() - 1
            };
            names.append("Novo servidor");
            combo.set_selected(n as u32);
        });
    }
    {
        let (state, names, combo, load) = (state.clone(), names.clone(), combo.clone(), load.clone());
        del_btn.connect_clicked(move |_| {
            let i = combo.selected() as usize;
            {
                let mut st = state.borrow_mut();
                if st.profiles.len() <= 1 || i >= st.profiles.len() {
                    return;
                }
                st.profiles.remove(i);
                st.current_profile = 0;
            }
            names.remove(i as u32);
            combo.set_selected(0);
            load();
        });
    }

    let p = page("Conexão", "network-server-symbolic", &[profiles_group, server_group, auth_group, behavior_group]);
    p.add(&rows.dirs_group);
    p
}

fn dir_row(rows: &Rc<ProfileRows>, state: &State, sel: &(impl Fn() -> usize + Clone + 'static), dir: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(gtk::glib::markup_escape_text(dir).as_str()).build();
    let rm = gtk::Button::builder().icon_name("list-remove-symbolic").tooltip_text("Remover").valign(gtk::Align::Center).build();
    rm.add_css_class("flat");
    row.add_suffix(&rm);
    rows.dirs_group.add(&row);
    let (rows, state, sel, dir, row2) = (rows.clone(), state.clone(), sel.clone(), dir.to_string(), row.clone());
    rm.connect_clicked(move |_| {
        if let Some(p) = state.borrow_mut().profiles.get_mut(sel()) {
            p.download_dirs.retain(|d| *d != dir);
        }
        rows.dirs_group.remove(&row2);
        rows.dir_rows.borrow_mut().retain(|r| *r != row2);
    });
    row
}

pub fn show(w: &MainWindow) {
    let before = settings::get();
    let state: State = Rc::new(RefCell::new(before.clone()));
    let dialog = adw::PreferencesDialog::builder().title("Preferências").build();

    dialog.add(&connection_page(&state));

    let add_group = adw::PreferencesGroup::builder().title("Adicionar torrents").build();
    add_group.add(&switch(&state, "Mostrar opções ao adicionar", Some("Escolher pasta, arquivos e prioridade antes de adicionar"), |s| s.add_options_dialog, |s, v| s.add_options_dialog = v));
    add_group.add(&switch(&state, "Adicionar pausado", None, |s| s.add_start_paused, |s, v| s.add_start_paused = v));
    add_group.add(&switch(&state, "Mandar o .torrent local para a lixeira depois de adicionar", None, |s| s.delete_torrent_after_add, |s, v| s.delete_torrent_after_add = v));
    let notify_group = adw::PreferencesGroup::builder().title("Notificações").build();
    notify_group.add(&switch(&state, "Torrent adicionado", None, |s| s.notify_added, |s, v| s.notify_added = v));
    notify_group.add(&switch(&state, "Download concluído", None, |s| s.notify_complete, |s, v| s.notify_complete = v));
    let tray_group = adw::PreferencesGroup::builder()
        .title("Bandeja do sistema")
        .description("No GNOME, o ícone só aparece com a extensão AppIndicator instalada.")
        .build();
    let show_tray = switch(&state, "Mostrar ícone na bandeja", None, |s| s.show_tray, |s, v| s.show_tray = v);
    let minimize = switch(&state, "Fechar a janela minimiza para a bandeja", None, |s| s.minimize_to_tray, |s, v| s.minimize_to_tray = v);
    show_tray.bind_property("active", &minimize, "sensitive").sync_create().build();
    tray_group.add(&show_tray);
    tray_group.add(&minimize);
    let start_group = adw::PreferencesGroup::builder().title("Início").build();
    let autostart = switch(&state, "Iniciar com o computador", Some("Abre o TrRemote ao entrar na sessão"), |s| s.autostart, |s, v| s.autostart = v);
    let in_tray = switch(&state, "Começar na bandeja", Some("Não mostra a janela ao iniciar; precisa do ícone na bandeja ligado"), |s| s.start_in_tray, |s, v| s.start_in_tray = v);
    let sync_in_tray = {
        let (autostart, show_tray, in_tray) = (autostart.clone(), show_tray.clone(), in_tray.clone());
        move || in_tray.set_sensitive(autostart.is_active() && show_tray.is_active())
    };
    sync_in_tray();
    autostart.connect_active_notify({
        let f = sync_in_tray.clone();
        move |_| f()
    });
    show_tray.connect_active_notify(move |_| sync_in_tray());
    start_group.add(&autostart);
    start_group.add(&in_tray);
    dialog.add(&page("Geral", "preferences-system-symbolic", &[start_group, add_group, notify_group, tray_group]));

    let update_group = adw::PreferencesGroup::builder().title("Atualização").build();
    update_group.add(&spin(&state, "Intervalo (segundos)", 1.0, 3600.0, |s| s.update_interval, |s, v| s.update_interval = v));
    update_group.add(&switch(&state, "Buscar só os torrents ativos", Some("Mais leve; a lista completa é buscada de tempos em tempos"), |s| s.update_active_only, |s, v| s.update_active_only = v));
    update_group.add(&spin(&state, "Lista completa a cada N atualizações", 1.0, 1000.0, |s| s.full_update_every, |s, v| s.full_update_every = v));
    let view_group = adw::PreferencesGroup::builder().title("Barra lateral").build();
    view_group.add(&switch(&state, "Mostrar filtros por tracker", None, |s| s.show_tracker_filters, |s, v| s.show_tracker_filters = v));
    view_group.add(&switch(&state, "Mostrar filtros por pasta", None, |s| s.show_dir_filters, |s, v| s.show_dir_filters = v));
    dialog.add(&page("Atualização", "view-refresh-symbolic", &[update_group, view_group]));

    let w2 = w.clone();
    dialog.connect_closed(move |_| {
        let new = state.borrow().clone();
        settings::update(|s| {
            let ui = s.ui.clone();
            *s = new.clone();
            s.ui = ui; // o estado da janela é cuidado pela própria janela
        });
        w2.apply_settings(&before);
    });
    dialog.present(Some(&w.window()));
}

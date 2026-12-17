//! Janela principal: lista de torrents, barra lateral, painel de detalhes,
//! barra de status, ações e atualização periódica.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::json;
use trremote::rpc::{
    self, AddOptions, AddSource, Client, Ids, LIST_FIELDS, QueueMove, Session, SessionStats,
    TorrentGet,
};

use crate::autostart;
use crate::columns::{self, ColumnDef};
use crate::details::Details;
use crate::dialogs;
use crate::filters::{ViewFilter, host_of, normalize_dir};
use crate::format;
use crate::graph::SpeedGraph;
use crate::notify;
use crate::runtime::spawn;
use crate::settings::{self, ColumnState, Settings, UiState};
use crate::sidebar::Sidebar;
use crate::torrent_object::TorrentObject;
use crate::tray::{Tray, TrayCmd};

/// Ações que dependem de haver torrents selecionados.
const SELECTION_ACTIONS: &[&str] = &[
    "start", "start-now", "pause", "verify", "reannounce", "remove", "remove-data",
    "copy-magnet", "queue-top", "queue-up", "queue-down", "queue-bottom", "properties", "move",
];

/// Ações que precisam de conexão.
const CONNECTED_ACTIONS: &[&str] = &[
    "start-all", "pause-all", "add-file", "add-url", "remote-prefs", "stats", "refresh",
];

thread_local! {
    /// Saindo de verdade (não só minimizando para a bandeja).
    static QUITTING: Cell<bool> = const { Cell::new(false) };
}

/// Fecha todas as janelas e encerra o app (salvando o estado).
pub fn quit(app: &gtk::Application) {
    QUITTING.with(|q| q.set(true));
    // Salva aqui mesmo: com um diálogo aberto, `close()` fecharia só o diálogo.
    for w in app.windows() {
        if let Some(mw) = MainWindow::from_window(&w) {
            mw.save_ui_state();
            mw.tray.borrow_mut().take();
        }
    }
    app.quit();
}

pub struct Inner {
    window: adw::ApplicationWindow,
    title: adw::WindowTitle,
    toasts: adw::ToastOverlay,
    client: RefCell<Arc<Client>>,

    store: gio::ListStore,
    index: RefCell<HashMap<i64, TorrentObject>>,
    filter: gtk::CustomFilter,
    view_filter: Rc<RefCell<ViewFilter>>,
    search: Rc<RefCell<String>>,
    selection: gtk::MultiSelection,
    column_view: gtk::ColumnView,
    columns: Vec<(&'static ColumnDef, gtk::ColumnViewColumn)>,
    context_menu: gtk::PopoverMenu,
    search_bar: gtk::SearchBar,
    split: adw::OverlaySplitView,
    sidebar: RefCell<Option<Sidebar>>,
    details: RefCell<Option<Details>>,
    paned: gtk::Paned,
    profiles_menu: gio::Menu,

    status_label: gtk::Label,
    space_label: gtk::Label,
    down_label: gtk::Label,
    up_label: gtk::Label,
    alt_speed: gtk::ToggleButton,
    graph: SpeedGraph,
    alt_speed_handler: RefCell<Option<glib::SignalHandlerId>>,

    session: RefCell<Option<Session>>,
    tick: Cell<u32>,
    busy: Cell<bool>,
    pending: Cell<bool>,
    loaded: Cell<bool>,
    connected: Cell<bool>,
    /// O usuário quer estar conectado (pode ter desconectado pelo menu).
    enabled: Cell<bool>,
    /// Muda a cada troca de servidor; respostas de uma conexão antiga são descartadas.
    generation: Cell<u64>,
    /// Já houve uma carga completa (para não notificar torrents antigos como "adicionados").
    first_load_done: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
    tray: RefCell<Option<Tray>>,
    /// O ícone está de fato visível numa bandeja (só então dá para minimizar para ela).
    tray_visible: Cell<bool>,
    /// Iniciou sem mostrar a janela; se a bandeja falhar, a janela aparece.
    hidden_start: Cell<bool>,
}

#[derive(Clone)]
pub struct MainWindow(Rc<Inner>);

impl std::ops::Deref for MainWindow {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

struct RefreshResult {
    full: bool,
    torrents: TorrentGet,
    stats: SessionStats,
    session: Option<Session>,
    free_space: Option<i64>,
}

fn icon_button(icon: &str, tooltip: &str, action: &str) -> gtk::Button {
    gtk::Button::builder().icon_name(icon).tooltip_text(tooltip).action_name(action).build()
}

fn speed_box(icon: &str, label: &gtk::Label) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.append(&gtk::Image::from_icon_name(icon));
    label.add_css_class("numeric");
    b.append(label);
    b
}

fn context_menu_model() -> gio::Menu {
    let menu = gio::Menu::new();
    let s = gio::Menu::new();
    s.append(Some("Iniciar"), Some("win.start"));
    s.append(Some("Iniciar agora"), Some("win.start-now"));
    s.append(Some("Pausar"), Some("win.pause"));
    menu.append_section(None, &s);

    let s = gio::Menu::new();
    s.append(Some("Propriedades…"), Some("win.properties"));
    s.append(Some("Mover dados…"), Some("win.move"));
    s.append(Some("Verificar dados"), Some("win.verify"));
    s.append(Some("Reanunciar"), Some("win.reannounce"));
    s.append(Some("Copiar link magnet"), Some("win.copy-magnet"));
    let queue = gio::Menu::new();
    queue.append(Some("Mover para o topo"), Some("win.queue-top"));
    queue.append(Some("Subir"), Some("win.queue-up"));
    queue.append(Some("Descer"), Some("win.queue-down"));
    queue.append(Some("Mover para o fim"), Some("win.queue-bottom"));
    s.append_submenu(Some("Fila"), &queue);
    menu.append_section(None, &s);

    let s = gio::Menu::new();
    s.append(Some("Remover…"), Some("win.remove"));
    s.append(Some("Remover e apagar dados…"), Some("win.remove-data"));
    menu.append_section(None, &s);
    menu
}

fn add_menu_model() -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Arquivo .torrent…"), Some("win.add-file"));
    menu.append(Some("Link magnet ou URL…"), Some("win.add-url"));
    menu
}

impl MainWindow {
    pub fn new(app: &adw::Application) -> Self {
        let s = settings::get();
        let ui = s.ui.clone();
        let client = Arc::new(Client::new(s.profile().connection()));
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("TrRemote")
            .default_width(ui.width.max(600))
            .default_height(ui.height.max(400))
            .maximized(ui.maximized)
            .build();

        // ---- Modelo: store → filtro → ordenação → seleção ----
        let store = gio::ListStore::new::<TorrentObject>();
        let view_filter = Rc::new(RefCell::new(ViewFilter::default()));
        let search = Rc::new(RefCell::new(String::new()));
        let filter = {
            let vf = view_filter.clone();
            let search = search.clone();
            gtk::CustomFilter::new(move |obj| {
                let t = obj.downcast_ref::<TorrentObject>().unwrap().torrent();
                let q = search.borrow();
                vf.borrow().matches(&t) && (q.is_empty() || t.name.to_lowercase().contains(q.as_str()))
            })
        };
        let filter_model = gtk::FilterListModel::new(Some(store.clone()), Some(filter.clone()));
        let sort_model = gtk::SortListModel::new(Some(filter_model), None::<gtk::Sorter>);
        let selection = gtk::MultiSelection::new(Some(sort_model.clone()));

        let column_view = gtk::ColumnView::new(Some(selection.clone()));
        column_view.set_reorderable(true);
        column_view.set_show_row_separators(false);
        column_view.add_css_class("data-table");
        sort_model.set_sorter(column_view.sorter().as_ref());
        let columns = columns::build(&column_view, &selection);
        restore_columns(&column_view, &columns, &ui);

        let context_menu = gtk::PopoverMenu::from_model(Some(&context_menu_model()));
        context_menu.set_parent(&column_view);
        context_menu.set_has_arrow(false);
        context_menu.set_halign(gtk::Align::Start);

        // ---- Barra de título ----
        let title = adw::WindowTitle::new("TrRemote", "");
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));

        let sidebar_toggle = gtk::ToggleButton::builder()
            .icon_name("sidebar-show-symbolic")
            .tooltip_text("Mostrar barra lateral")
            .active(ui.sidebar_visible)
            .build();
        header.pack_start(&sidebar_toggle);
        header.pack_start(
            &gtk::MenuButton::builder()
                .icon_name("list-add-symbolic")
                .tooltip_text("Adicionar torrent")
                .menu_model(&add_menu_model())
                .build(),
        );
        header.pack_start(&icon_button("media-playback-start-symbolic", "Iniciar", "win.start"));
        header.pack_start(&icon_button("media-playback-pause-symbolic", "Pausar", "win.pause"));
        header.pack_start(&icon_button("user-trash-symbolic", "Remover", "win.remove"));
        header.pack_start(&icon_button("document-properties-symbolic", "Propriedades", "win.properties"));

        let profiles_menu = gio::Menu::new();
        let main_menu = gio::Menu::new();
        let sec = gio::Menu::new();
        sec.append(Some("Iniciar todos"), Some("win.start-all"));
        sec.append(Some("Pausar todos"), Some("win.pause-all"));
        sec.append(Some("Atualizar agora"), Some("win.refresh"));
        main_menu.append_section(None, &sec);
        let sec = gio::Menu::new();
        let server_menu = gio::Menu::new();
        server_menu.append_section(None, &profiles_menu);
        let conn = gio::Menu::new();
        conn.append(Some("Conectar"), Some("win.connect"));
        conn.append(Some("Desconectar"), Some("win.disconnect"));
        server_menu.append_section(None, &conn);
        sec.append_submenu(Some("Servidor"), &server_menu);
        sec.append(Some("Preferências do servidor…"), Some("win.remote-prefs"));
        sec.append(Some("Estatísticas"), Some("win.stats"));
        main_menu.append_section(None, &sec);
        let sec = gio::Menu::new();
        sec.append(Some("Painel de detalhes"), Some("win.show-details"));
        let cols_menu = gio::Menu::new();
        for (def, _) in &columns {
            cols_menu.append(Some(def.title), Some(&format!("win.col-{}", def.id)));
        }
        sec.append_submenu(Some("Colunas"), &cols_menu);
        main_menu.append_section(None, &sec);
        let sec = gio::Menu::new();
        sec.append(Some("Preferências"), Some("win.preferences"));
        sec.append(Some("Sobre o TrRemote"), Some("win.about"));
        sec.append(Some("Sair"), Some("app.quit"));
        main_menu.append_section(None, &sec);
        header.pack_end(
            &gtk::MenuButton::builder()
                .icon_name("open-menu-symbolic")
                .tooltip_text("Menu principal")
                .menu_model(&main_menu)
                .primary(true)
                .build(),
        );
        let search_toggle = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text("Buscar")
            .build();
        header.pack_end(&search_toggle);

        // ---- Busca ----
        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text("Buscar torrents")
            .width_request(360)
            .build();
        let search_bar = gtk::SearchBar::builder().child(&search_entry).build();
        search_bar.connect_entry(&search_entry);
        search_bar.set_key_capture_widget(Some(&window));
        search_toggle
            .bind_property("active", &search_bar, "search-mode-enabled")
            .bidirectional()
            .build();

        // ---- Barra de status ----
        let status_label = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        status_label.add_css_class("dim-label");
        let space_label = gtk::Label::new(None);
        space_label.add_css_class("dim-label");
        space_label.add_css_class("numeric");
        let down_label = gtk::Label::new(None);
        let up_label = gtk::Label::new(None);
        let alt_speed = gtk::ToggleButton::builder()
            .icon_name("power-profile-power-saver-symbolic")
            .tooltip_text("Velocidade alternativa")
            .sensitive(false)
            .build();
        alt_speed.add_css_class("flat");
        let statusbar = gtk::Box::builder()
            .spacing(18)
            .margin_top(2)
            .margin_bottom(2)
            .margin_start(12)
            .margin_end(6)
            .build();
        statusbar.append(&status_label);
        statusbar.append(&space_label);
        // Velocidades: clicar abre o gráfico dos últimos minutos.
        let speeds = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        speeds.append(&speed_box("go-down-symbolic", &down_label));
        speeds.append(&speed_box("go-up-symbolic", &up_label));
        let graph = SpeedGraph::new();
        graph.widget.set_size_request(520, 240);
        let speed_button = gtk::MenuButton::builder()
            .child(&speeds)
            .popover(&gtk::Popover::builder().child(&graph.widget).build())
            .tooltip_text("Gráfico de velocidade")
            .build();
        speed_button.add_css_class("flat");
        statusbar.append(&speed_button);
        statusbar.append(&alt_speed);

        // ---- Montagem ----
        let scrolled = gtk::ScrolledWindow::builder().child(&column_view).vexpand(true).build();
        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Vertical)
            .start_child(&scrolled)
            .resize_start_child(true)
            .shrink_start_child(false)
            .resize_end_child(false)
            .shrink_end_child(false)
            .position(ui.paned_position.max(150))
            .build();
        let split = adw::OverlaySplitView::builder()
            .content(&paned)
            .min_sidebar_width(200.0)
            .max_sidebar_width(280.0)
            .build();
        sidebar_toggle
            .bind_property("active", &split, "show-sidebar")
            .bidirectional()
            .sync_create()
            .build();

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.add_top_bar(&search_bar);
        toolbar.set_content(Some(&split));
        toolbar.add_bottom_bar(&statusbar);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&toolbar));
        window.set_content(Some(&toasts));

        let this = MainWindow(Rc::new(Inner {
            window,
            title,
            toasts,
            client: RefCell::new(client.clone()),
            store,
            index: RefCell::default(),
            filter,
            view_filter,
            search,
            selection,
            column_view,
            columns,
            context_menu,
            search_bar,
            split,
            sidebar: RefCell::default(),
            details: RefCell::default(),
            paned,
            profiles_menu,
            status_label,
            space_label,
            down_label,
            up_label,
            alt_speed,
            graph,
            alt_speed_handler: RefCell::default(),
            session: RefCell::default(),
            tick: Cell::new(0),
            busy: Cell::new(false),
            pending: Cell::new(false),
            loaded: Cell::new(false),
            connected: Cell::new(false),
            enabled: Cell::new(false),
            generation: Cell::new(0),
            first_load_done: Cell::new(false),
            timer: RefCell::default(),
            tray: RefCell::default(),
            tray_visible: Cell::new(false),
            hidden_start: Cell::new(false),
        }));

        // Barra lateral.
        let weak = Rc::downgrade(&this.0);
        let sidebar = Sidebar::new(move |f| {
            if let Some(inner) = weak.upgrade() {
                MainWindow(inner).set_view_filter(f);
            }
        });
        sidebar.set_groups_visible(s.show_tracker_filters, s.show_dir_filters);
        this.split.set_sidebar(Some(&sidebar.widget));
        *this.sidebar.borrow_mut() = Some(sidebar);

        // Painel de detalhes.
        let weak_toast = Rc::downgrade(&this.0);
        let weak_changed = Rc::downgrade(&this.0);
        let details = Details::new(
            client,
            &this.window,
            move |msg| {
                if let Some(inner) = weak_toast.upgrade() {
                    MainWindow(inner).toast(&msg);
                }
            },
            move || {
                if let Some(inner) = weak_changed.upgrade() {
                    MainWindow(inner).refresh();
                }
            },
        );
        details.widget.set_size_request(-1, 220);
        details.widget.set_visible(ui.details_visible);
        details.show_page(&ui.details_page);
        this.paned.set_end_child(Some(&details.widget));
        *this.details.borrow_mut() = Some(details);

        let weak = Rc::downgrade(&this.0);
        search_entry.connect_search_changed(move |e| {
            if let Some(inner) = weak.upgrade() {
                *inner.search.borrow_mut() = e.text().to_lowercase();
                inner.filter.changed(gtk::FilterChange::Different);
            }
        });

        let weak = Rc::downgrade(&this.0);
        let handler = this.alt_speed.connect_toggled(move |b| {
            if let Some(inner) = weak.upgrade() {
                MainWindow(inner).set_alt_speed(b.is_active());
            }
        });
        *this.alt_speed_handler.borrow_mut() = Some(handler);

        this.setup_actions(&ui);
        this.setup_context_menu();

        let weak = Rc::downgrade(&this.0);
        this.selection.connect_selection_changed(move |_, _, _| {
            if let Some(inner) = weak.upgrade() {
                let w = MainWindow(inner);
                w.update_action_state();
                if let Some(d) = w.details.borrow().as_ref() {
                    d.set_selection(&w.selected_ids());
                }
            }
        });
        // Duplo clique / Enter numa linha abre as propriedades.
        let weak = Rc::downgrade(&this.0);
        this.column_view.connect_activate(move |_, pos| {
            if let Some(inner) = weak.upgrade() {
                if !inner.selection.is_selected(pos) {
                    inner.selection.select_item(pos, true);
                }
                dialogs::props::show(&MainWindow(inner));
            }
        });

        let weak = Rc::downgrade(&this.0);
        this.window.connect_close_request(move |win| {
            let Some(inner) = weak.upgrade() else { return glib::Propagation::Proceed };
            let w = MainWindow(inner);
            w.save_ui_state();
            let s = settings::get();
            let quitting = QUITTING.with(|q| q.get());
            if !quitting && s.show_tray && s.minimize_to_tray && w.tray_visible.get() {
                win.set_visible(false);
                return glib::Propagation::Stop;
            }
            w.tray.borrow_mut().take();
            glib::Propagation::Proceed
        });

        this.rebuild_profiles_menu();
        this.sync_tray();
        this.restart_timer();
        this.switch_connection(settings::get().profile().auto_connect);

        if let Ok(path) = std::env::var("TRR_SCREENSHOT") {
            this.screenshot_after_load(path);
        }

        // A janela mantém o estado vivo enquanto existir.
        unsafe { this.window.set_data("trr-main", this.clone()) };
        this
    }

    /// Recupera o `MainWindow` a partir da janela GTK.
    pub fn from_window(w: &gtk::Window) -> Option<Self> {
        unsafe { w.data::<MainWindow>("trr-main").map(|p| p.as_ref().clone()) }
    }

    pub fn present(&self) {
        self.window.present();
    }

    /// Início automático: mantém a janela escondida se a bandeja estiver ligada;
    /// se o ícone não puder ser criado, mostra a janela para o app não ficar invisível.
    pub fn start_hidden(&self) {
        if !settings::get().show_tray {
            self.present();
            return;
        }
        self.hidden_start.set(true);
    }

    // ---- Acesso usado pelos diálogos ----

    pub fn window(&self) -> adw::ApplicationWindow {
        self.window.clone()
    }

    pub fn client(&self) -> Arc<Client> {
        self.client.borrow().clone()
    }

    pub fn toast(&self, msg: &str) {
        self.toasts.add_toast(adw::Toast::new(msg));
    }

    pub fn server_version(&self) -> Option<String> {
        self.session
            .borrow()
            .as_ref()
            .map(|s| s.version.split_whitespace().next().unwrap_or(&s.version).to_string())
    }

    pub fn default_dir(&self) -> String {
        self.session.borrow().as_ref().map(|s| s.download_dir.clone()).unwrap_or_default()
    }

    pub fn torrent_dir(&self, id: i64) -> Option<String> {
        self.index.borrow().get(&id).map(|o| o.torrent().download_dir.clone())
    }

    /// Pastas sugeridas: as do perfil, a padrão do servidor e as já usadas.
    pub fn known_dirs(&self) -> Vec<String> {
        let mut out: Vec<String> = settings::get().profile().download_dirs.clone();
        out.push(normalize_dir(&self.default_dir()));
        let mut used: Vec<String> =
            self.index.borrow().values().map(|o| normalize_dir(&o.torrent().download_dir)).collect();
        used.sort();
        out.extend(used);
        let mut seen = HashSet::new();
        out.retain(|d| !d.is_empty() && seen.insert(d.clone()));
        out
    }

    pub fn selected_ids(&self) -> Vec<i64> {
        let s = &self.selection;
        (0..s.n_items())
            .filter(|&i| s.is_selected(i))
            .filter_map(|i| s.item(i).and_downcast::<TorrentObject>())
            .map(|o| o.id())
            .collect()
    }

    /// Executa uma chamada RPC e atualiza a lista em seguida.
    pub fn run(&self, fut: impl Future<Output = Result<(), rpc::Error>> + Send + 'static) {
        let this = self.clone();
        spawn(fut, move |res| {
            if let Err(e) = res {
                this.toast(&e.to_string());
            }
            this.refresh();
        });
    }

    /// Força uma atualização completa (inclui preferências do servidor).
    pub fn refresh_session(&self) {
        self.loaded.set(false);
        self.refresh();
    }

    // ---- Depuração ----

    /// Salva uma imagem da janela em `path` e fecha o app.
    fn screenshot_after_load(&self, path: String) {
        let weak = Rc::downgrade(&self.0);
        glib::timeout_add_seconds_local_once(2, move || {
            let Some(inner) = weak.upgrade() else { return };
            if let Some(n) = std::env::var("TRR_SCREENSHOT_SELECT").ok().and_then(|v| v.parse().ok()) {
                inner.selection.select_item(n, true);
            }
            if let (Ok(tab), Some(d)) = (std::env::var("TRR_SCREENSHOT_TAB"), inner.details.borrow().as_ref()) {
                d.show_page(&tab);
            }
            if let Ok(action) = std::env::var("TRR_SCREENSHOT_ACTION") {
                gtk::prelude::WidgetExt::activate_action(&inner.window, &format!("win.{action}"), None).ok();
            }
        });
        let weak = Rc::downgrade(&self.0);
        let delay = std::env::var("TRR_SCREENSHOT_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
        glib::timeout_add_seconds_local_once(delay, move || {
            let Some(inner) = weak.upgrade() else { return };
            let window = &inner.window;
            if let Some(native) = window.native() {
                let (w, h) = (window.width() as f64, window.height() as f64);
                let paintable = gtk::WidgetPaintable::new(Some(window));
                let snapshot = gtk::Snapshot::new();
                paintable.snapshot(&snapshot, w, h);
                if let Some(node) = snapshot.to_node() {
                    let texture = native.renderer().unwrap().render_texture(&node, None);
                    if let Err(e) = texture.save_to_png(&path) {
                        eprintln!("screenshot: {e}");
                    }
                }
            }
            if let Some(app) = window.application() {
                quit(&app);
            }
        });
    }

    // ---- Ações ----

    fn add_action(&self, name: &str, f: impl Fn(&MainWindow) + 'static) {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(&self.0);
        action.connect_activate(move |_, _| {
            if let Some(inner) = weak.upgrade() {
                f(&MainWindow(inner));
            }
        });
        self.window.add_action(&action);
    }

    fn add_toggle(&self, name: &str, initial: bool, f: impl Fn(&MainWindow, bool) + 'static) {
        let action = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
        let weak = Rc::downgrade(&self.0);
        action.connect_activate(move |a, _| {
            let v = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(true);
            a.set_state(&v.to_variant());
            if let Some(inner) = weak.upgrade() {
                f(&MainWindow(inner), v);
            }
        });
        self.window.add_action(&action);
    }

    fn on_selection<F, Fut>(&self, f: F)
    where
        F: FnOnce(Arc<Client>, Ids) -> Fut,
        Fut: Future<Output = Result<(), rpc::Error>> + Send + 'static,
    {
        let ids = self.selected_ids();
        if !ids.is_empty() {
            self.run(f(self.client(), Ids::List(ids)));
        }
    }

    fn setup_actions(&self, ui: &UiState) {
        self.add_action("start", |w| w.on_selection(|c, ids| async move { c.torrent_start(&ids).await }));
        self.add_action("start-now", |w| w.on_selection(|c, ids| async move { c.torrent_start_now(&ids).await }));
        self.add_action("pause", |w| w.on_selection(|c, ids| async move { c.torrent_stop(&ids).await }));
        self.add_action("verify", |w| w.on_selection(|c, ids| async move { c.torrent_verify(&ids).await }));
        self.add_action("reannounce", |w| w.on_selection(|c, ids| async move { c.torrent_reannounce(&ids).await }));
        for (name, dir) in [
            ("queue-top", QueueMove::Top),
            ("queue-up", QueueMove::Up),
            ("queue-down", QueueMove::Down),
            ("queue-bottom", QueueMove::Bottom),
        ] {
            self.add_action(name, move |w| w.on_selection(move |c, ids| async move { c.queue_move(&ids, dir).await }));
        }
        self.add_action("remove", |w| dialogs::misc::confirm_remove(w, false));
        self.add_action("remove-data", |w| dialogs::misc::confirm_remove(w, true));
        self.add_action("copy-magnet", |w| w.copy_magnet());
        self.add_action("properties", dialogs::props::show);
        self.add_action("move", dialogs::misc::move_data);
        self.add_action("start-all", |w| {
            let c = w.client();
            w.run(async move { c.torrent_start(&Ids::All).await })
        });
        self.add_action("pause-all", |w| {
            let c = w.client();
            w.run(async move { c.torrent_stop(&Ids::All).await })
        });
        self.add_action("add-file", |w| w.add_file());
        self.add_action("add-url", dialogs::misc::add_url);
        self.add_action("refresh", |w| w.refresh_session());
        self.add_action("find", |w| w.search_bar.set_search_mode(!w.search_bar.is_search_mode()));
        self.add_action("about", dialogs::misc::about);
        self.add_action("preferences", dialogs::prefs::show);
        self.add_action("remote-prefs", dialogs::remote_prefs::show);
        self.add_action("stats", dialogs::misc::stats);
        self.add_action("connect", |w| w.switch_connection(true));
        self.add_action("disconnect", |w| w.switch_connection(false));

        // Perfil em uso (itens de rádio no menu "Servidor").
        let current = settings::get().current_profile as i32;
        let action = gio::SimpleAction::new_stateful("profile", Some(glib::VariantTy::INT32), &current.to_variant());
        let weak = Rc::downgrade(&self.0);
        action.connect_activate(move |a, p| {
            let Some(i) = p.and_then(|p| p.get::<i32>()) else { return };
            a.set_state(&i.to_variant());
            settings::update(|s| s.current_profile = i as usize);
            if let Some(inner) = weak.upgrade() {
                MainWindow(inner).switch_connection(true);
            }
        });
        self.window.add_action(&action);

        self.add_toggle("show-details", ui.details_visible, |w, visible| {
            if let Some(d) = w.details.borrow().as_ref() {
                d.widget.set_visible(visible);
                d.refresh();
            }
        });

        // Mostrar/ocultar colunas.
        for (def, col) in &self.columns {
            let col = col.clone();
            self.add_toggle(&format!("col-{}", def.id), col.is_visible(), move |_, v| col.set_visible(v));
        }

        if let Some(app) = self.window.application() {
            app.set_accels_for_action("win.show-details", &["<Ctrl>i"]);
            app.set_accels_for_action("win.preferences", &["<Ctrl>comma"]);
            app.set_accels_for_action("win.properties", &["<Alt>Return"]);
        }

        // Delete só na lista (para não atrapalhar a edição de texto da busca).
        let shortcuts = gtk::ShortcutController::new();
        for (trigger, action) in [("Delete", "win.remove"), ("<Shift>Delete", "win.remove-data")] {
            shortcuts.add_shortcut(gtk::Shortcut::new(
                gtk::ShortcutTrigger::parse_string(trigger),
                Some(gtk::NamedAction::new(action)),
            ));
        }
        self.column_view.add_controller(shortcuts);
    }

    fn setup_context_menu(&self) {
        let gesture = gtk::GestureClick::builder().button(3).build();
        let weak = Rc::downgrade(&self.0);
        gesture.connect_pressed(move |_, _, x, y| {
            let Some(inner) = weak.upgrade() else { return };
            if inner.selection.selection().is_empty() {
                return;
            }
            inner.context_menu.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            inner.context_menu.popup();
        });
        self.column_view.add_controller(gesture);
    }

    fn set_enabled(&self, name: &str, enabled: bool) {
        if let Some(a) = self.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            a.set_enabled(enabled);
        }
    }

    fn update_action_state(&self) {
        let online = self.connected.get();
        let has_selection = online && !self.selection.selection().is_empty();
        for name in SELECTION_ACTIONS {
            self.set_enabled(name, has_selection);
        }
        for name in CONNECTED_ACTIONS {
            self.set_enabled(name, self.enabled.get());
        }
        self.set_enabled("connect", !self.enabled.get());
        self.set_enabled("disconnect", self.enabled.get());
        self.alt_speed.set_sensitive(online);
    }

    fn rebuild_profiles_menu(&self) {
        let s = settings::get();
        self.profiles_menu.remove_all();
        for (i, p) in s.profiles.iter().enumerate() {
            let item = gio::MenuItem::new(Some(&p.name), None);
            item.set_action_and_target_value(Some("win.profile"), Some(&(i as i32).to_variant()));
            self.profiles_menu.append_item(&item);
        }
        if let Some(a) = self.window.lookup_action("profile").and_downcast::<gio::SimpleAction>() {
            a.set_state(&(s.current_profile as i32).to_variant());
        }
    }

    fn restore_selection(&self, ids: &[i64]) {
        let mut current = self.selected_ids();
        current.sort_unstable();
        let mut wanted = ids.to_vec();
        wanted.sort_unstable();
        if current == wanted {
            return;
        }
        let want: HashSet<i64> = ids.iter().copied().collect();
        let n = self.selection.n_items();
        let selected = gtk::Bitset::new_empty();
        for i in 0..n {
            if let Some(o) = self.selection.item(i).and_downcast::<TorrentObject>() {
                if want.contains(&o.id()) {
                    selected.add(i);
                }
            }
        }
        self.selection.set_selection(&selected, &gtk::Bitset::new_range(0, n));
    }

    fn copy_magnet(&self) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let c = self.client();
        let this = self.clone();
        spawn(
            async move { c.torrent_get(&Ids::List(ids), &["id", "magnetLink"]).await },
            move |res| match res {
                Ok(r) => {
                    let links: Vec<&str> =
                        r.torrents.iter().map(|t| t.magnet_link.as_str()).filter(|l| !l.is_empty()).collect();
                    this.window.clipboard().set_text(&links.join("\n"));
                    this.toast(if links.len() == 1 { "Link magnet copiado" } else { "Links magnet copiados" });
                }
                Err(e) => this.toast(&e.to_string()),
            },
        );
    }

    fn set_alt_speed(&self, enabled: bool) {
        let c = self.client();
        let this = self.clone();
        spawn(async move { c.session_set(json!({ "alt-speed-enabled": enabled })).await }, move |res| {
            match res {
                Ok(()) => this.toast(if enabled {
                    "Velocidade alternativa ativada"
                } else {
                    "Velocidade alternativa desativada"
                }),
                Err(e) => this.toast(&e.to_string()),
            }
            this.refresh_session();
        });
    }

    // ---- Adicionar ----

    fn add_file(&self) {
        let torrent_filter = gtk::FileFilter::new();
        torrent_filter.set_name(Some("Arquivos torrent"));
        torrent_filter.add_pattern("*.torrent");
        torrent_filter.add_mime_type("application/x-bittorrent");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&torrent_filter);
        let dialog = gtk::FileDialog::builder().title("Adicionar torrents").filters(&filters).modal(true).build();

        let this = self.clone();
        glib::spawn_future_local(async move {
            let Ok(files) = dialog.open_multiple_future(Some(&this.window)).await else { return };
            let files: Vec<gio::File> = files.iter::<gio::File>().filter_map(Result::ok).collect();
            this.open_files(files).await;
        });
    }

    /// Abre arquivos .torrent e links (também usado ao abrir pelo sistema).
    pub fn open_sources(&self, files: Vec<gio::File>) {
        let this = self.clone();
        glib::spawn_future_local(async move { this.open_files(files).await });
    }

    async fn open_files(&self, files: Vec<gio::File>) {
        for file in files {
            let uri = file.uri().to_string();
            if uri.starts_with("magnet:") || uri.starts_with("http://") || uri.starts_with("https://") {
                self.add_source(AddSource::Url(uri), None);
                continue;
            }
            match file.load_contents_future().await {
                Ok((bytes, _)) => self.add_source(AddSource::Metainfo(bytes.to_vec()), Some(file)),
                Err(e) => self.toast(&format!("Não foi possível ler o arquivo: {e}")),
            }
        }
    }

    /// Adiciona respeitando a preferência "mostrar opções ao adicionar".
    pub fn add_source(&self, source: AddSource, local_file: Option<gio::File>) {
        let s = settings::get();
        if s.add_options_dialog {
            dialogs::add::show(self, source, local_file);
        } else {
            let opts = AddOptions { paused: s.add_start_paused, ..Default::default() };
            let trash = if s.delete_torrent_after_add { local_file } else { None };
            self.add_with_options(source, opts, trash);
        }
    }

    pub fn add_with_options(&self, source: AddSource, opts: AddOptions, trash: Option<gio::File>) {
        let c = self.client();
        let this = self.clone();
        spawn(async move { c.torrent_add(source, opts).await }, move |res| match res {
            Ok(v) => {
                let name = |k: &str| v[k]["name"].as_str().map(str::to_owned);
                if let Some(n) = name("torrent-added") {
                    this.toast(&format!("Adicionado: {n}"));
                } else if let Some(n) = name("torrent-duplicate") {
                    this.toast(&format!("Já está na lista: {n}"));
                }
                if let Some(f) = trash {
                    glib::spawn_future_local(async move {
                        let _ = f.trash_future(glib::Priority::DEFAULT).await;
                    });
                }
                this.refresh();
            }
            Err(e) => this.toast(&format!("Não foi possível adicionar: {e}")),
        });
    }

    // ---- Filtro ----

    fn set_view_filter(&self, f: ViewFilter) {
        *self.view_filter.borrow_mut() = f;
        self.filter.changed(gtk::FilterChange::Different);
    }

    // ---- Configurações ----

    /// Aplica mudanças feitas no diálogo de preferências.
    pub fn apply_settings(&self, before: &Settings) {
        let s = settings::get();
        if s.current_profile != before.current_profile || s.profile().connection() != before.profile().connection() {
            self.switch_connection(true);
        } else if s.profile().name != before.profile().name {
            self.update_title();
        }
        if s.update_interval != before.update_interval {
            self.restart_timer();
        }
        if let Some(sb) = self.sidebar.borrow().as_ref() {
            sb.set_groups_visible(s.show_tracker_filters, s.show_dir_filters);
            let all: Vec<TorrentObject> = self.index.borrow().values().cloned().collect();
            sb.update(&all);
        }
        self.rebuild_profiles_menu();
        self.sync_tray();
        if (s.autostart, s.start_in_tray, s.show_tray) != (before.autostart, before.start_in_tray, before.show_tray) {
            self.sync_autostart();
        }
    }

    /// Grava ou remove o atalho de início automático conforme as preferências.
    pub fn sync_autostart(&self) {
        let s = settings::get();
        let hidden = s.start_in_tray && s.show_tray;
        if let Err(e) = autostart::apply(s.autostart, hidden) {
            self.toast(&format!("Não foi possível configurar o início automático: {e}"));
        }
    }

    fn save_ui_state(&self) {
        let (width, height) = self.window.default_size();
        let cols = self.column_view.columns();
        let columns: Vec<ColumnState> = (0..cols.n_items())
            .filter_map(|i| cols.item(i).and_downcast::<gtk::ColumnViewColumn>())
            // A coluna de preenchimento não tem ID e não é salva.
            .filter_map(|c| c.id().map(|id| (id, c)))
            .map(|(id, c)| ColumnState {
                id: id.to_string(),
                visible: c.is_visible(),
                width: c.fixed_width(),
            })
            .collect();
        let sorter = self.column_view.sorter().and_downcast::<gtk::ColumnViewSorter>();
        let sort_column = sorter
            .as_ref()
            .and_then(|s| s.primary_sort_column())
            .and_then(|c| c.id())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let sort_descending =
            sorter.map(|s| s.primary_sort_order() == gtk::SortType::Descending).unwrap_or(false);
        let details = self.details.borrow();
        let ui = UiState {
            width,
            height,
            maximized: self.window.is_maximized(),
            paned_position: self.paned.position(),
            sidebar_visible: self.split.shows_sidebar(),
            details_visible: details.as_ref().map(|d| d.widget.is_visible()).unwrap_or(true),
            details_page: details.as_ref().map(|d| d.current_page()).unwrap_or_default(),
            columns,
            sort_column,
            sort_descending,
        };
        settings::update(|s| s.ui = ui);
    }

    fn restart_timer(&self) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        let weak = Rc::downgrade(&self.0);
        let id = glib::timeout_add_seconds_local(settings::get().update_interval, move || match weak.upgrade() {
            Some(inner) => {
                MainWindow(inner).refresh();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        *self.timer.borrow_mut() = Some(id);
    }

    fn update_title(&self) {
        let s = settings::get();
        let p = s.profile();
        let mut subtitle = format!("{} · {}", p.name, host_of(&p.url()));
        if let Some(v) = self.server_version() {
            subtitle.push_str(&format!(" · Transmission {v}"));
        }
        self.title.set_subtitle(&subtitle);
    }

    /// Troca para o perfil atual das configurações (conectando ou não).
    fn switch_connection(&self, connect: bool) {
        let client = Arc::new(Client::new(settings::get().profile().connection()));
        *self.client.borrow_mut() = client.clone();
        if let Some(d) = self.details.borrow().as_ref() {
            d.set_client(client);
        }
        self.generation.set(self.generation.get() + 1);
        self.busy.set(false);
        self.pending.set(false);
        self.loaded.set(false);
        self.connected.set(false);
        self.first_load_done.set(false);
        self.tick.set(0);
        self.session.replace(None);
        self.index.borrow_mut().clear();
        self.store.remove_all();
        if let Some(sb) = self.sidebar.borrow().as_ref() {
            sb.update(&[]);
        }
        self.space_label.set_text("");
        self.graph.clear();
        self.down_label.set_text("");
        self.up_label.set_text("");
        self.enabled.set(connect);
        self.update_title();
        self.status_label.set_text(if connect { "Conectando…" } else { "Desconectado" });
        self.update_action_state();
        if connect {
            self.refresh();
        }
    }

    // ---- Bandeja ----

    fn sync_tray(&self) {
        let want = settings::get().show_tray;
        let has = self.tray.borrow().is_some();
        if want == has {
            return;
        }
        if !want {
            self.tray.borrow_mut().take();
            self.tray_visible.set(false);
            return;
        }
        let weak = Rc::downgrade(&self.0);
        let weak2 = weak.clone();
        Tray::spawn(
            move |cmd| {
                if let Some(inner) = weak.upgrade() {
                    MainWindow(inner).on_tray(cmd);
                }
            },
            move |res| match res {
                Ok(tray) => {
                    if let Some(inner) = weak2.upgrade() {
                        *inner.tray.borrow_mut() = Some(tray);
                        inner.tray_visible.set(true);
                    }
                }
                Err(e) => {
                    eprintln!("Bandeja do sistema indisponível: {e}");
                    if let Some(inner) = weak2.upgrade() {
                        let w = MainWindow(inner);
                        w.toast(&format!("Bandeja do sistema indisponível: {e}"));
                        if w.hidden_start.replace(false) {
                            w.present();
                        }
                    }
                }
            },
        );
    }

    fn on_tray(&self, cmd: TrayCmd) {
        match cmd {
            TrayCmd::ToggleWindow => {
                if self.window.is_visible() && self.window.is_active() {
                    self.save_ui_state();
                    self.window.set_visible(false);
                } else {
                    self.window.present();
                }
            }
            TrayCmd::StartAll => self.activate("start-all"),
            TrayCmd::PauseAll => self.activate("pause-all"),
            TrayCmd::AltSpeed(on) => self.set_alt_speed(on),
            TrayCmd::Visible(v) => {
                self.tray_visible.set(v);
                // Se a bandeja sumiu com a janela escondida, mostra a janela de novo.
                if !v && !self.window.is_visible() {
                    self.window.present();
                }
            }
            TrayCmd::Quit => {
                if let Some(app) = self.window.application() {
                    quit(&app);
                }
            }
        }
    }

    fn activate(&self, action: &str) {
        if let Some(a) = self.window.lookup_action(action) {
            a.activate(None);
        }
    }

    // ---- Atualização ----

    pub fn refresh(&self) {
        if !self.enabled.get() {
            return;
        }
        if self.busy.get() {
            self.pending.set(true);
            return;
        }
        self.busy.set(true);
        let s = settings::get();
        let tick = self.tick.get();
        self.tick.set(tick + 1);
        let full = !self.loaded.get() || !s.update_active_only || tick % s.full_update_every.max(1) == 0;

        let generation = self.generation.get();
        let c = self.client();
        let this = self.clone();
        spawn(
            async move {
                let session = if full { Some(c.session_get().await?) } else { None };
                let free_space = match &session {
                    Some(s) => c.free_space(&s.download_dir).await.ok(),
                    None => None,
                };
                let ids = if full { Ids::All } else { Ids::RecentlyActive };
                let torrents = c.torrent_get(&ids, LIST_FIELDS).await?;
                let stats = c.session_stats().await?;
                Ok::<_, rpc::Error>(RefreshResult { full, torrents, stats, session, free_space })
            },
            move |res| {
                if this.generation.get() != generation {
                    return; // resposta de uma conexão anterior
                }
                this.busy.set(false);
                match res {
                    Ok(r) => this.apply(r),
                    Err(e) => this.on_error(&e),
                }
                if this.pending.replace(false) {
                    this.refresh();
                }
            },
        );
    }

    fn apply(&self, r: RefreshResult) {
        self.connected.set(true);
        if r.full {
            self.loaded.set(true);
        }
        let s = settings::get();
        let notify_ready = self.first_load_done.get();
        let app = self.window.application();
        let selected = self.selected_ids();

        {
            let mut index = self.index.borrow_mut();
            let removed: Vec<i64> = if r.full {
                let seen: HashSet<i64> = r.torrents.torrents.iter().map(|t| t.id).collect();
                index.keys().filter(|id| !seen.contains(id)).copied().collect()
            } else {
                r.torrents.removed
            };
            for id in removed {
                if let Some(obj) = index.remove(&id) {
                    if let Some(pos) = self.store.find(&obj) {
                        self.store.remove(pos);
                    }
                }
            }
            let mut added = Vec::new();
            for t in r.torrents.torrents {
                let complete = t.left_until_done == 0 && t.metadata_percent_complete >= 1.0;
                match index.get(&t.id) {
                    Some(obj) => {
                        let was_incomplete = obj.torrent().left_until_done > 0;
                        if was_incomplete && complete && s.notify_complete {
                            if let Some(app) = &app {
                                notify::send(app, &format!("done-{}", t.hash_string), "Download concluído", &t.name);
                            }
                        }
                        obj.update(t);
                    }
                    None => {
                        if notify_ready && s.notify_added {
                            if let Some(app) = &app {
                                notify::send(app, &format!("added-{}", t.hash_string), "Torrent adicionado", &t.name);
                            }
                        }
                        let obj = TorrentObject::new(t);
                        index.insert(obj.id(), obj.clone());
                        added.push(obj);
                    }
                }
            }
            if !added.is_empty() {
                self.store.extend_from_slice(&added);
            }
        }
        if r.full {
            self.first_load_done.set(true);
        }

        // Valores mudaram: reordena e refiltra, preservando a seleção.
        if let Some(sorter) = self.column_view.sorter() {
            sorter.changed(gtk::SorterChange::Different);
        }
        self.filter.changed(gtk::FilterChange::Different);
        self.restore_selection(&selected);

        let all: Vec<TorrentObject> = self.index.borrow().values().cloned().collect();
        if let Some(sidebar) = self.sidebar.borrow().as_ref() {
            sidebar.update(&all);
        }
        if let Some(d) = self.details.borrow().as_ref() {
            if let Some(s) = &r.session {
                d.rpc_version.set(s.rpc_version);
            }
            d.refresh();
        }

        if let Some(sess) = r.session {
            let alt = sess.alt_speed_enabled;
            *self.session.borrow_mut() = Some(sess);
            self.update_title();
            if let Some(h) = self.alt_speed_handler.borrow().as_ref() {
                self.alt_speed.block_signal(h);
                self.alt_speed.set_active(alt);
                self.alt_speed.unblock_signal(h);
            }
        }
        if let Some(bytes) = r.free_space {
            self.space_label.set_text(&format!("{} livres", format::size(bytes)));
        }
        let st = &r.stats;
        self.status_label.set_text(&format!(
            "{} torrents · {} ativos · {} pausados",
            st.torrent_count, st.active_torrent_count, st.paused_torrent_count
        ));
        let (down, up) = (format::speed_always(st.download_speed), format::speed_always(st.upload_speed));
        self.down_label.set_text(&down);
        self.up_label.set_text(&up);
        self.graph.push(st.download_speed, st.upload_speed);
        if let Some(tray) = self.tray.borrow().as_ref() {
            tray.update(format!("↓ {down}   ↑ {up}\n{} torrents", st.torrent_count), self.alt_speed.is_active());
        }
        self.update_action_state();
    }

    fn on_error(&self, e: &rpc::Error) {
        self.loaded.set(false);
        let msg = e.to_string();
        // Só avisa na transição para desconectado (ou na primeira tentativa).
        if self.connected.replace(false) || self.tick.get() <= 1 {
            self.toast(&format!("Sem conexão com o servidor: {msg}"));
        }
        self.status_label.set_text(&format!("Desconectado — {msg}. Tentando de novo…"));
        self.down_label.set_text("");
        self.up_label.set_text("");
        self.update_action_state();
    }
}

/// Reaplica ordem, visibilidade, largura e ordenação salvas das colunas.
fn restore_columns(view: &gtk::ColumnView, columns: &[(&'static ColumnDef, gtk::ColumnViewColumn)], ui: &UiState) {
    let mut pos = 0;
    for cs in &ui.columns {
        if let Some((_, col)) = columns.iter().find(|(d, _)| d.id == cs.id) {
            view.insert_column(pos, col);
            col.set_visible(cs.visible);
            if cs.width > 0 {
                col.set_fixed_width(cs.width);
            }
            pos += 1;
        }
    }
    let sort = columns.iter().find(|(d, _)| d.id == ui.sort_column).unwrap_or(&columns[0]);
    let order = if ui.sort_descending { gtk::SortType::Descending } else { gtk::SortType::Ascending };
    view.sort_by_column(Some(&sort.1), order);
}

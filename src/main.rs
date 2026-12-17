mod autostart;
mod columns;
mod details;
mod dialogs;
mod files;
mod filters;
mod format;
mod graph;
mod notify;
mod row_object;
mod runtime;
mod settings;
mod sidebar;
mod table;
mod torrent_object;
mod tray;
mod window;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::window::MainWindow;

pub const APP_ID: &str = "io.github.pedrohmartini.TrRemote";

thread_local! {
    /// Iniciado com `--background` (início automático).
    static BACKGROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn main_window(app: &adw::Application) -> MainWindow {
    app.windows()
        .iter()
        .find_map(MainWindow::from_window)
        .unwrap_or_else(|| MainWindow::new(app))
}

fn main() -> glib::ExitCode {
    let mut flags = gio::ApplicationFlags::HANDLES_OPEN;
    if std::env::var_os("TRR_SCREENSHOT").is_some() {
        // Depuração: não reaproveita uma instância já aberta.
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();

    app.connect_startup(|app| {
        // Segue o tema claro/escuro do GNOME.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);

        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("display"),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        // Rodando do código-fonte (cargo run), o ícone ainda não está instalado no sistema.
        let icons = concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons");
        if std::path::Path::new(icons).is_dir() {
            gtk::IconTheme::for_display(&gtk::gdk::Display::default().expect("display")).add_search_path(icons);
        }
        gtk::Window::set_default_icon_name(APP_ID);

        let quit = gio::ActionEntry::builder("quit")
            .activate(|app: &adw::Application, _, _| window::quit(app.upcast_ref()))
            .build();
        app.add_action_entries([quit]);
        app.set_accels_for_action("app.quit", &["<Ctrl>q"]);
        app.set_accels_for_action("win.add-file", &["<Ctrl>o"]);
        app.set_accels_for_action("win.add-url", &["<Ctrl>u"]);
        app.set_accels_for_action("win.find", &["<Ctrl>f"]);
        app.set_accels_for_action("win.refresh", &["F5"]);
    });

    app.add_main_option(
        "background",
        glib::Char::from(0),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Inicia sem mostrar a janela (usa a bandeja)",
        None,
    );
    app.connect_handle_local_options(|_, opts| {
        if opts.contains("background") {
            BACKGROUND.with(|b| b.set(true));
        }
        std::ops::ControlFlow::Continue(())
    });

    app.connect_activate(|app| {
        let w = main_window(app);
        // Só o primeiro início pode ser em segundo plano; reabrir o app mostra a janela.
        if BACKGROUND.with(|b| b.replace(false)) {
            w.start_hidden();
        } else {
            w.present();
        }
    });

    // Arquivos .torrent e links magnet abertos pelo sistema (ou pela linha de comando).
    app.connect_open(|app, files, _| {
        let w = main_window(app);
        w.present();
        w.open_sources(files.to_vec());
    });

    app.run()
}

//! Barra lateral: filtros por status, tracker e pasta, com contagem.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;

use crate::filters::{StateFilter, ViewFilter, normalize_dir, tracker_hosts};
use crate::torrent_object::TorrentObject;

struct Entry {
    filter: ViewFilter,
    row: gtk::ListBoxRow,
    count: gtk::Label,
}

struct Inner {
    list: gtk::ListBox,
    entries: RefCell<Vec<Entry>>,
    /// Linhas criadas dinamicamente (títulos + trackers + pastas).
    dynamic: RefCell<Vec<gtk::ListBoxRow>>,
    groups: RefCell<(Vec<String>, Vec<String>)>,
    current: RefCell<ViewFilter>,
    suppress: Cell<bool>,
    /// Mostrar os grupos (trackers, pastas).
    show_groups: Cell<(bool, bool)>,
    on_change: Box<dyn Fn(ViewFilter)>,
}

#[derive(Clone)]
pub struct Sidebar {
    pub widget: gtk::ScrolledWindow,
    inner: Rc<Inner>,
}

fn make_row(icon: &str, text: &str, tooltip: Option<&str>) -> (gtk::ListBoxRow, gtk::Label) {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    b.append(&gtk::Image::from_icon_name(icon));
    b.append(
        &gtk::Label::builder()
            .label(text)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build(),
    );
    let count = gtk::Label::new(None);
    count.add_css_class("dim-label");
    count.add_css_class("numeric");
    b.append(&count);
    let row = gtk::ListBoxRow::builder().child(&b).build();
    row.set_tooltip_text(tooltip);
    (row, count)
}

fn make_heading(text: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .margin_top(12)
        .margin_bottom(4)
        .margin_start(6)
        .build();
    label.add_css_class("heading");
    label.add_css_class("dim-label");
    gtk::ListBoxRow::builder()
        .child(&label)
        .selectable(false)
        .activatable(false)
        .build()
}

impl Sidebar {
    pub fn new(on_change: impl Fn(ViewFilter) + 'static) -> Self {
        let list = gtk::ListBox::new();
        list.add_css_class("navigation-sidebar");
        list.set_selection_mode(gtk::SelectionMode::Browse);

        let inner = Rc::new(Inner {
            list: list.clone(),
            entries: RefCell::default(),
            dynamic: RefCell::default(),
            groups: RefCell::default(),
            current: RefCell::default(),
            suppress: Cell::new(false),
            show_groups: Cell::new((true, true)),
            on_change: Box::new(on_change),
        });

        for state in StateFilter::ALL {
            let (row, count) = make_row(state.icon(), state.label(), None);
            list.append(&row);
            inner.entries.borrow_mut().push(Entry { filter: ViewFilter::State(state), row, count });
        }
        list.select_row(inner.entries.borrow().first().map(|e| &e.row));

        let weak = Rc::downgrade(&inner);
        list.connect_row_selected(move |_, row| {
            let (Some(inner), Some(row)) = (weak.upgrade(), row) else { return };
            if inner.suppress.get() {
                return;
            }
            let filter = inner.entries.borrow().iter().find(|e| &e.row == row).map(|e| e.filter.clone());
            if let Some(f) = filter {
                *inner.current.borrow_mut() = f.clone();
                (inner.on_change)(f);
            }
        });

        let widget = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .build();
        Self { widget, inner }
    }

    /// Atualiza contagens e, se mudou, a lista de trackers/pastas.
    pub fn update(&self, torrents: &[TorrentObject]) {
        let mut trackers = BTreeSet::new();
        let mut dirs = BTreeSet::new();
        let (show_trackers, show_dirs) = self.inner.show_groups.get();
        for o in torrents {
            let t = o.torrent();
            if show_trackers {
                trackers.extend(tracker_hosts(&t));
            }
            if show_dirs {
                dirs.insert(normalize_dir(&t.download_dir));
            }
        }
        let groups = (trackers.into_iter().collect(), dirs.into_iter().collect());
        if *self.inner.groups.borrow() != groups {
            self.rebuild_dynamic(&groups);
            *self.inner.groups.borrow_mut() = groups;
        }

        for e in self.inner.entries.borrow().iter() {
            let n = torrents.iter().filter(|o| e.filter.matches(&o.torrent())).count();
            e.count.set_text(&n.to_string());
        }
    }

    pub fn set_groups_visible(&self, trackers: bool, dirs: bool) {
        self.inner.show_groups.set((trackers, dirs));
    }

    fn rebuild_dynamic(&self, (trackers, dirs): &(Vec<String>, Vec<String>)) {
        let inner = &self.inner;
        inner.suppress.set(true);

        for row in inner.dynamic.borrow_mut().drain(..) {
            inner.list.remove(&row);
        }
        inner.entries.borrow_mut().retain(|e| matches!(e.filter, ViewFilter::State(_)));

        let add_group = |title: &str, items: &[String], icon: &str, make: fn(&str) -> ViewFilter| {
            if items.is_empty() {
                return;
            }
            let heading = make_heading(title);
            inner.list.append(&heading);
            inner.dynamic.borrow_mut().push(heading);
            for item in items {
                let label = item.rsplit('/').find(|s| !s.is_empty()).unwrap_or(item);
                let (row, count) = make_row(icon, label, Some(item));
                inner.list.append(&row);
                inner.dynamic.borrow_mut().push(row.clone());
                inner.entries.borrow_mut().push(Entry { filter: make(item), row, count });
            }
        };
        add_group("Trackers", trackers, "network-server-symbolic", |s| ViewFilter::Tracker(s.into()));
        add_group("Pastas", dirs, "folder-symbolic", |s| ViewFilter::Dir(s.into()));

        // Mantém o filtro escolhido; se ele sumiu, volta para "Todos".
        let current = inner.current.borrow().clone();
        let entries = inner.entries.borrow();
        let row = entries.iter().find(|e| e.filter == current).map(|e| e.row.clone());
        let fallback = row.is_none();
        let row = row.unwrap_or_else(|| entries[0].row.clone());
        drop(entries);
        inner.list.select_row(Some(&row));
        inner.suppress.set(false);

        if fallback {
            *inner.current.borrow_mut() = ViewFilter::default();
            (inner.on_change)(ViewFilter::default());
        }
    }
}

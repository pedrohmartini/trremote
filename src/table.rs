//! Tabela genérica (ColumnView) para listas simples: peers e trackers.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::row_object::RowObject;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Progress,
}

pub struct Column<T> {
    pub title: &'static str,
    pub width: i32,
    pub expand: bool,
    pub kind: Kind,
    pub text: fn(&T) -> String,
    pub cmp: fn(&T, &T) -> Ordering,
    /// Só para `Kind::Progress`.
    pub fraction: fn(&T) -> f64,
}

pub fn no_fraction<T>(_: &T) -> f64 {
    0.0
}

const HANDLER_KEY: &str = "trr-row-handler";

fn make_widget(kind: Kind) -> gtk::Widget {
    match kind {
        Kind::Text => gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build()
            .upcast(),
        Kind::Number => {
            let l = gtk::Label::builder().xalign(1.0).build();
            l.add_css_class("numeric");
            l.upcast()
        }
        Kind::Progress => {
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
    }
}

fn render<T: 'static>(col: &Column<T>, widget: &gtk::Widget, value: &T) {
    let text = (col.text)(value);
    match col.kind {
        Kind::Text | Kind::Number => {
            let l = widget.downcast_ref::<gtk::Label>().unwrap();
            if col.kind == Kind::Text {
                l.set_tooltip_text(Some(&text));
            }
            l.set_text(&text);
        }
        Kind::Progress => {
            let bar = widget.first_child().and_downcast::<gtk::ProgressBar>().unwrap();
            bar.set_fraction((col.fraction)(value).clamp(0.0, 1.0));
            bar.next_sibling().and_downcast::<gtk::Label>().unwrap().set_text(&text);
        }
    }
}

pub struct Table<T: 'static> {
    pub widget: gtk::ScrolledWindow,
    pub view: gtk::ColumnView,
    pub selection: gtk::MultiSelection,
    store: gio::ListStore,
    rows: RefCell<HashMap<String, RowObject>>,
    key: fn(&T) -> String,
}

impl<T: 'static> Table<T> {
    pub fn new(columns: &'static [Column<T>], key: fn(&T) -> String) -> Rc<Self> {
        let store = gio::ListStore::new::<RowObject>();
        let sort_model = gtk::SortListModel::new(Some(store.clone()), None::<gtk::Sorter>);
        let selection = gtk::MultiSelection::new(Some(sort_model.clone()));
        let view = gtk::ColumnView::new(Some(selection.clone()));
        view.add_css_class("data-table");
        view.set_reorderable(true);
        sort_model.set_sorter(view.sorter().as_ref());

        for col in columns {
            let factory = gtk::SignalListItemFactory::new();
            factory.connect_setup(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                item.set_child(Some(&make_widget(col.kind)));
            });
            factory.connect_bind(move |_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let obj = item.item().and_downcast::<RowObject>().unwrap();
                let widget = item.child().unwrap();
                render(col, &widget, &obj.get::<T>());
                let h = obj.connect_updated(move |o| render(col, &widget, &o.get::<T>()));
                unsafe { item.set_data(HANDLER_KEY, h) };
            });
            factory.connect_unbind(|_, item| {
                let item = item.downcast_ref::<gtk::ListItem>().unwrap();
                let h = unsafe { item.steal_data::<glib::SignalHandlerId>(HANDLER_KEY) };
                if let (Some(obj), Some(h)) = (item.item().and_downcast::<RowObject>(), h) {
                    obj.disconnect(h);
                }
            });
            let c = gtk::ColumnViewColumn::new(Some(col.title), Some(factory));
            c.set_resizable(true);
            c.set_fixed_width(col.width);
            c.set_expand(col.expand);
            let cmp = col.cmp;
            c.set_sorter(Some(&gtk::CustomSorter::new(move |a, b| {
                let a = a.downcast_ref::<RowObject>().unwrap().get::<T>();
                let b = b.downcast_ref::<RowObject>().unwrap().get::<T>();
                cmp(&a, &b).into()
            })));
            view.append_column(&c);
        }

        let widget = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
        Rc::new(Self { widget, view, selection, store, rows: RefCell::default(), key })
    }

    /// Substitui o conteúdo, atualizando no lugar as linhas que já existiam
    /// (assim a seleção e a rolagem não se perdem).
    pub fn set_rows(&self, values: Vec<T>) {
        let mut rows = self.rows.borrow_mut();
        let keys: HashSet<String> = values.iter().map(|v| (self.key)(v)).collect();
        let gone: Vec<String> = rows.keys().filter(|k| !keys.contains(*k)).cloned().collect();
        for k in gone {
            if let Some(obj) = rows.remove(&k) {
                if let Some(pos) = self.store.find(&obj) {
                    self.store.remove(pos);
                }
            }
        }
        let mut added = Vec::new();
        for v in values {
            let k = (self.key)(&v);
            match rows.get(&k) {
                Some(obj) => obj.set(v),
                None => {
                    let obj = RowObject::new(v);
                    rows.insert(k, obj.clone());
                    added.push(obj);
                }
            }
        }
        if !added.is_empty() {
            self.store.extend_from_slice(&added);
        }
        drop(rows);
        if let Some(s) = self.view.sorter() {
            s.changed(gtk::SorterChange::Different);
        }
    }

    pub fn clear(&self) {
        self.rows.borrow_mut().clear();
        self.store.remove_all();
    }

    pub fn selected(&self) -> Vec<Rc<T>> {
        let s = &self.selection;
        (0..s.n_items())
            .filter(|&i| s.is_selected(i))
            .filter_map(|i| s.item(i).and_downcast::<RowObject>())
            .map(|o| o.get::<T>())
            .collect()
    }
}

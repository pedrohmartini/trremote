//! Liga linhas do libadwaita a chaves de um objeto JSON (sessão ou torrent) e
//! registra só o que o usuário mudou, para enviar num único `*-set`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use serde_json::{Map, Value};

#[derive(Clone)]
pub struct Binder {
    original: Rc<Map<String, Value>>,
    changes: Rc<RefCell<Map<String, Value>>>,
}

impl Binder {
    pub fn new(values: Map<String, Value>) -> Self {
        Self { original: Rc::new(values), changes: Rc::default() }
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.original.get(key)
    }

    pub fn set(&self, key: &str, v: Value) {
        let mut ch = self.changes.borrow_mut();
        if self.original.get(key) == Some(&v) {
            ch.remove(key);
        } else {
            ch.insert(key.to_string(), v);
        }
    }

    pub fn changes(&self) -> Map<String, Value> {
        self.changes.borrow().clone()
    }

    pub fn switch(&self, title: &str, subtitle: Option<&str>, key: &str) -> adw::SwitchRow {
        let row = adw::SwitchRow::builder().title(title).build();
        if let Some(s) = subtitle {
            row.set_subtitle(s);
        }
        row.set_active(self.value(key).and_then(Value::as_bool).unwrap_or(false));
        let (b, key) = (self.clone(), key.to_string());
        row.connect_active_notify(move |r| b.set(&key, Value::Bool(r.is_active())));
        row
    }

    /// Campo numérico. Com `digits == 0` grava inteiro; senão, decimal.
    pub fn spin(&self, title: &str, key: &str, min: f64, max: f64, step: f64, digits: u32) -> adw::SpinRow {
        let row = adw::SpinRow::with_range(min, max, step);
        row.set_title(title);
        row.set_digits(digits);
        row.set_value(self.value(key).and_then(Value::as_f64).unwrap_or(min));
        let (b, key) = (self.clone(), key.to_string());
        row.connect_value_notify(move |r| {
            let v = if digits == 0 { Value::from(r.value().round() as i64) } else { Value::from(r.value()) };
            b.set(&key, v);
        });
        row
    }

    pub fn entry(&self, title: &str, key: &str) -> adw::EntryRow {
        let row = adw::EntryRow::builder().title(title).build();
        row.set_text(self.value(key).and_then(Value::as_str).unwrap_or(""));
        let (b, key) = (self.clone(), key.to_string());
        row.connect_changed(move |r| b.set(&key, Value::from(r.text().to_string())));
        row
    }

    pub fn combo(&self, title: &str, key: &str, options: &[(Value, &str)]) -> adw::ComboRow {
        let labels: Vec<&str> = options.iter().map(|(_, l)| *l).collect();
        let row = adw::ComboRow::builder()
            .title(title)
            .model(&gtk::StringList::new(&labels))
            .build();
        let current = self.value(key);
        let pos = options.iter().position(|(v, _)| Some(v) == current).unwrap_or(0);
        row.set_selected(pos as u32);
        let values: Vec<Value> = options.iter().map(|(v, _)| v.clone()).collect();
        let (b, key) = (self.clone(), key.to_string());
        row.connect_selected_notify(move |r| {
            if let Some(v) = values.get(r.selected() as usize) {
                b.set(&key, v.clone());
            }
        });
        row
    }
}

/// Deixa `target` habilitado só quando `switch` está ligado.
pub fn enable_with(switch: &adw::SwitchRow, target: &impl IsA<gtk::Widget>) {
    switch.bind_property("active", target, "sensitive").sync_create().build();
}

/// Grupo de preferências com título e linhas.
pub fn group(title: &str, rows: &[&gtk::Widget]) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    for r in rows {
        g.add(*r);
    }
    g
}

pub fn page(title: &str, icon: &str, groups: &[adw::PreferencesGroup]) -> adw::PreferencesPage {
    let p = adw::PreferencesPage::builder().title(title).icon_name(icon).build();
    for g in groups {
        p.add(g);
    }
    p
}

/// Menu de pastas sugeridas para um campo de destino.
pub fn folder_menu_button(entry: &impl IsA<gtk::Editable>, dirs: &[String]) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name("folder-symbolic")
        .tooltip_text("Pastas usadas")
        .valign(gtk::Align::Center)
        .sensitive(!dirs.is_empty())
        .build();
    button.add_css_class("flat");
    let menu = gio::Menu::new();
    for d in dirs {
        menu.append(Some(d), Some(&format!("dest.pick('{}')", d.replace('\\', "\\\\").replace('\'', "\\'"))));
    }
    button.set_menu_model(Some(&menu));
    let group = gio::SimpleActionGroup::new();
    let action = gio::SimpleAction::new("pick", Some(glib_str_type()));
    let entry = entry.clone().upcast::<gtk::Editable>();
    action.connect_activate(move |_, p| {
        if let Some(s) = p.and_then(|p| p.get::<String>()) {
            entry.set_text(&s);
        }
    });
    group.add_action(&action);
    button.insert_action_group("dest", Some(&group));
    button
}

fn glib_str_type() -> &'static gtk::glib::VariantTy {
    gtk::glib::VariantTy::STRING
}

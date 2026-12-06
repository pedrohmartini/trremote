//! Notificações da área de trabalho.

use gtk::gio;
use gtk::prelude::*;

pub fn send(app: &gtk::Application, id: &str, title: &str, body: &str) {
    let n = gio::Notification::new(title);
    n.set_body(Some(body));
    n.set_icon(&gio::ThemedIcon::new(crate::APP_ID));
    app.send_notification(Some(id), &n);
}

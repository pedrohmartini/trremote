//! GObject que embrulha um `Torrent` para os modelos de lista do GTK.
//! Emite "updated" quando os dados mudam, e as células se redesenham.

use std::cell::{Ref, RefCell};
use std::sync::OnceLock;

use gtk::glib;
use gtk::glib::subclass::Signal;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use trremote::rpc::Torrent;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct TorrentObject {
        pub data: RefCell<Torrent>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TorrentObject {
        const NAME: &'static str = "TrrTorrentObject";
        type Type = super::TorrentObject;
    }

    impl ObjectImpl for TorrentObject {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("updated").build()])
        }
    }
}

glib::wrapper! {
    pub struct TorrentObject(ObjectSubclass<imp::TorrentObject>);
}

impl TorrentObject {
    pub fn new(t: Torrent) -> Self {
        let obj: Self = glib::Object::new();
        *obj.imp().data.borrow_mut() = t;
        obj
    }

    pub fn torrent(&self) -> Ref<'_, Torrent> {
        self.imp().data.borrow()
    }

    pub fn id(&self) -> i64 {
        self.torrent().id
    }

    pub fn update(&self, t: Torrent) {
        *self.imp().data.borrow_mut() = t;
        self.emit_by_name::<()>("updated", &[]);
    }

    pub fn connect_updated<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("updated", false, move |args| {
            let obj = args[0].get::<Self>().expect("TorrentObject");
            f(&obj);
            None
        })
    }
}

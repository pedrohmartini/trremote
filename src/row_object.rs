//! GObject genérico que guarda qualquer valor Rust (`Rc<dyn Any>`) para usar
//! em modelos de lista. Emite "updated" quando o valor é trocado.

use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use gtk::glib;
use gtk::glib::subclass::Signal;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct RowObject {
        pub data: RefCell<Option<Rc<dyn Any>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RowObject {
        const NAME: &'static str = "TrrRowObject";
        type Type = super::RowObject;
    }

    impl ObjectImpl for RowObject {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("updated").build()])
        }
    }
}

glib::wrapper! {
    pub struct RowObject(ObjectSubclass<imp::RowObject>);
}

impl RowObject {
    pub fn new<T: 'static>(value: T) -> Self {
        let obj: Self = glib::Object::new();
        *obj.imp().data.borrow_mut() = Some(Rc::new(value));
        obj
    }

    pub fn get<T: 'static>(&self) -> Rc<T> {
        self.imp().data.borrow().clone().expect("RowObject vazio").downcast::<T>().expect("tipo do RowObject")
    }

    pub fn set<T: 'static>(&self, value: T) {
        *self.imp().data.borrow_mut() = Some(Rc::new(value));
        self.emit_by_name::<()>("updated", &[]);
    }

    pub fn connect_updated<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("updated", false, move |args| {
            f(&args[0].get::<Self>().expect("RowObject"));
            None
        })
    }
}

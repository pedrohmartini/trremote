//! Aba "Arquivos": árvore de pastas/arquivos do torrent, com escolha do que
//! baixar, prioridade e renomear.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use trremote::rpc::{FileStat, TorrentFile};

use crate::format;

// ---------------------------------------------------------------- FileNode

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wanted {
    #[default]
    Yes,
    No,
    Mixed,
}

#[derive(Debug, Clone, Default)]
pub struct NodeData {
    pub name: String,
    /// Caminho completo dentro do torrent (o que a RPC de renomear espera).
    pub path: String,
    pub is_dir: bool,
    /// Índices dos arquivos (o próprio, ou todos os de dentro da pasta).
    pub indices: Vec<i64>,
    pub size: i64,
    pub done: i64,
    pub wanted: Wanted,
    /// `None` = prioridades diferentes dentro da pasta.
    pub priority: Option<i64>,
}

mod imp {
    use std::sync::OnceLock;

    use gtk::glib::subclass::Signal;

    use super::*;

    #[derive(Default)]
    pub struct FileNode {
        pub data: RefCell<NodeData>,
        pub children: RefCell<Option<gio::ListStore>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for FileNode {
        const NAME: &'static str = "TrrFileNode";
        type Type = super::FileNode;
    }

    impl ObjectImpl for FileNode {
        fn signals() -> &'static [Signal] {
            static SIGNALS: OnceLock<Vec<Signal>> = OnceLock::new();
            SIGNALS.get_or_init(|| vec![Signal::builder("updated").build()])
        }
    }
}

glib::wrapper! {
    pub struct FileNode(ObjectSubclass<imp::FileNode>);
}

impl FileNode {
    fn new(name: &str, path: &str, is_dir: bool) -> Self {
        let obj: Self = glib::Object::new();
        {
            let mut d = obj.imp().data.borrow_mut();
            d.name = name.into();
            d.path = path.into();
            d.is_dir = is_dir;
        }
        if is_dir {
            *obj.imp().children.borrow_mut() = Some(gio::ListStore::new::<FileNode>());
        }
        obj
    }

    pub fn data(&self) -> std::cell::Ref<'_, NodeData> {
        self.imp().data.borrow()
    }

    fn children(&self) -> Option<gio::ListStore> {
        self.imp().children.borrow().clone()
    }

    fn child_nodes(&self) -> Vec<FileNode> {
        self.children()
            .map(|s| s.iter::<FileNode>().filter_map(Result::ok).collect())
            .unwrap_or_default()
    }

    fn connect_updated<F: Fn(&Self) + 'static>(&self, f: F) -> glib::SignalHandlerId {
        self.connect_local("updated", false, move |args| {
            f(&args[0].get::<Self>().unwrap());
            None
        })
    }

    /// Recalcula os valores (recursivo) a partir de files/fileStats e avisa as células.
    fn recompute(&self, files: &[TorrentFile], stats: &[FileStat]) {
        let is_dir = self.data().is_dir;
        {
            let mut d = self.imp().data.borrow_mut();
            if !is_dir {
                let i = d.indices[0] as usize;
                let f = files.get(i).cloned().unwrap_or_default();
                let st = stats.get(i).cloned().unwrap_or_default();
                d.size = f.length;
                d.done = f.bytes_completed;
                d.wanted = if st.wanted { Wanted::Yes } else { Wanted::No };
                d.priority = Some(st.priority);
            }
        }
        if is_dir {
            let kids = self.child_nodes();
            for k in &kids {
                k.recompute(files, stats);
            }
            let mut d = self.imp().data.borrow_mut();
            d.size = 0;
            d.done = 0;
            d.indices.clear();
            let mut wanted = None;
            let mut prio: Option<Option<i64>> = None;
            for k in &kids {
                let kd = k.data();
                d.size += kd.size;
                d.done += kd.done;
                d.indices.extend_from_slice(&kd.indices);
                wanted = Some(match wanted {
                    None => kd.wanted,
                    Some(w) if w == kd.wanted => w,
                    _ => Wanted::Mixed,
                });
                prio = Some(match prio {
                    None => kd.priority,
                    Some(p) if p == kd.priority => p,
                    _ => None,
                });
            }
            d.wanted = wanted.unwrap_or_default();
            d.priority = prio.flatten();
        }
        self.emit_by_name::<()>("updated", &[]);
    }
}

/// Monta a árvore a partir dos caminhos ("Pasta/sub/arquivo.mkv").
fn build_tree(files: &[TorrentFile]) -> Vec<FileNode> {
    let mut roots: Vec<FileNode> = Vec::new();
    let mut dirs: BTreeMap<String, FileNode> = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        let parts: Vec<&str> = f.name.split('/').filter(|p| !p.is_empty()).collect();
        let mut parent: Option<FileNode> = None;
        let mut path = String::new();
        for (depth, part) in parts.iter().enumerate() {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(part);
            let is_leaf = depth == parts.len() - 1;
            let node = if is_leaf {
                let n = FileNode::new(part, &path, false);
                n.imp().data.borrow_mut().indices = vec![i as i64];
                n
            } else if let Some(d) = dirs.get(&path) {
                parent = Some(d.clone());
                continue;
            } else {
                let d = FileNode::new(part, &path, true);
                dirs.insert(path.clone(), d.clone());
                d
            };
            match &parent {
                Some(p) => p.children().unwrap().append(&node),
                None => roots.push(node.clone()),
            }
            parent = Some(node);
        }
    }
    roots
}

// ---------------------------------------------------------------- Colunas

fn priority_text(p: Option<i64>) -> &'static str {
    match p {
        None => "Mista",
        Some(p) if p < 0 => "Baixa",
        Some(0) => "Normal",
        Some(_) => "Alta",
    }
}

fn fraction(d: &NodeData) -> f64 {
    if d.size > 0 { d.done as f64 / d.size as f64 } else { 0.0 }
}

const HANDLER_KEY: &str = "trr-file-handler";
const TOGGLE_KEY: &str = "trr-toggle-handler";

fn node_of(item: &gtk::ListItem) -> Option<FileNode> {
    item.item()
        .and_downcast::<gtk::TreeListRow>()
        .and_then(|r| r.item())
        .and_downcast::<FileNode>()
}

/// Liga o redesenho da célula ao sinal "updated" do nó.
fn bind_updates(item: &gtk::ListItem, render: impl Fn(&FileNode) + 'static) {
    let Some(node) = node_of(item) else { return };
    render(&node);
    let h = node.connect_updated(move |n| render(n));
    unsafe { item.set_data(HANDLER_KEY, h) };
}

fn unbind_updates(item: &gtk::ListItem) {
    let h = unsafe { item.steal_data::<glib::SignalHandlerId>(HANDLER_KEY) };
    if let (Some(node), Some(h)) = (node_of(item), h) {
        node.disconnect(h);
    }
}

fn sorter(cmp: fn(&NodeData, &NodeData) -> Ordering) -> gtk::CustomSorter {
    gtk::CustomSorter::new(move |a, b| {
        let a = a.downcast_ref::<FileNode>().unwrap().data();
        let b = b.downcast_ref::<FileNode>().unwrap().data();
        // Pastas sempre antes dos arquivos.
        b.is_dir.cmp(&a.is_dir).then_with(|| cmp(&a, &b)).into()
    })
}

fn simple_column(
    title: &str,
    width: i32,
    numeric: bool,
    text: fn(&NodeData) -> String,
    cmp: fn(&NodeData, &NodeData) -> Ordering,
) -> gtk::ColumnViewColumn {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let l = gtk::Label::builder().xalign(if numeric { 1.0 } else { 0.0 }).build();
        if numeric {
            l.add_css_class("numeric");
        }
        item.downcast_ref::<gtk::ListItem>().unwrap().set_child(Some(&l));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let label = item.child().and_downcast::<gtk::Label>().unwrap();
        bind_updates(item, move |n| label.set_text(&text(&n.data())));
    });
    factory.connect_unbind(|_, item| unbind_updates(item.downcast_ref().unwrap()));
    let col = gtk::ColumnViewColumn::new(Some(title), Some(factory));
    col.set_fixed_width(width);
    col.set_resizable(true);
    col.set_sorter(Some(&sorter(cmp)));
    col
}

// ---------------------------------------------------------------- Aba

pub enum FileChange {
    Wanted(Vec<i64>, bool),
    Priority(Vec<i64>, i64),
    Rename { path: String, name: String },
}

pub struct FilesTab {
    pub widget: gtk::ScrolledWindow,
    view: gtk::ColumnView,
    root: gio::ListStore,
    tree: gtk::TreeListModel,
    selection: gtk::MultiSelection,
    menu: gtk::PopoverMenu,
    /// Torrent e lista de nomes atualmente mostrados (para saber quando refazer a árvore).
    shown: RefCell<(Option<i64>, Vec<String>)>,
    nodes: RefCell<Vec<FileNode>>,
    on_change: RefCell<Option<Box<dyn Fn(FileChange)>>>,
    window_parent: RefCell<Option<gtk::Widget>>,
    building: Cell<bool>,
    /// Modo "local": arquivos de um .torrent ainda não adicionado (sem progresso nem renomear).
    local: bool,
}

impl FilesTab {
    pub fn new(local: bool) -> Rc<Self> {
        let root = gio::ListStore::new::<FileNode>();
        let tree = gtk::TreeListModel::new(root.clone(), false, false, |item| {
            item.downcast_ref::<FileNode>()
                .and_then(|n| n.children())
                .map(|s| s.upcast::<gio::ListModel>())
        });
        let sort_model = gtk::SortListModel::new(Some(tree.clone()), None::<gtk::Sorter>);
        let selection = gtk::MultiSelection::new(Some(sort_model.clone()));
        let view = gtk::ColumnView::new(Some(selection.clone()));
        view.add_css_class("data-table");
        sort_model.set_sorter(Some(&gtk::TreeListRowSorter::new(view.sorter())));

        let menu_model = gio::Menu::new();
        let s = gio::Menu::new();
        s.append(Some("Baixar"), Some("files.want"));
        s.append(Some("Ignorar"), Some("files.skip"));
        menu_model.append_section(None, &s);
        let s = gio::Menu::new();
        s.append(Some("Prioridade alta"), Some("files.priority-high"));
        s.append(Some("Prioridade normal"), Some("files.priority-normal"));
        s.append(Some("Prioridade baixa"), Some("files.priority-low"));
        menu_model.append_section(None, &s);
        if !local {
            let s = gio::Menu::new();
            s.append(Some("Renomear…"), Some("files.rename"));
            menu_model.append_section(None, &s);
        }
        let s = gio::Menu::new();
        s.append(Some("Expandir tudo"), Some("files.expand-all"));
        s.append(Some("Recolher tudo"), Some("files.collapse-all"));
        menu_model.append_section(None, &s);
        let menu = gtk::PopoverMenu::from_model(Some(&menu_model));
        menu.set_parent(&view);
        menu.set_has_arrow(false);
        menu.set_halign(gtk::Align::Start);

        let widget = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
        let this = Rc::new(Self {
            widget,
            view,
            root,
            tree,
            selection,
            menu,
            shown: RefCell::default(),
            nodes: RefCell::default(),
            on_change: RefCell::default(),
            window_parent: RefCell::default(),
            building: Cell::new(false),
            local,
        });
        this.build_columns();
        this.build_actions();
        this
    }

    pub fn connect_change(&self, f: impl Fn(FileChange) + 'static) {
        *self.on_change.borrow_mut() = Some(Box::new(f));
    }

    fn emit(&self, c: FileChange) {
        if let Some(f) = self.on_change.borrow().as_ref() {
            f(c);
        }
    }

    fn build_columns(self: &Rc<Self>) {
        // Nome (com expansor de árvore e ícone)
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            b.append(&gtk::Image::new());
            b.append(
                &gtk::Label::builder()
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::Middle)
                    .build(),
            );
            let exp = gtk::TreeExpander::new();
            exp.set_child(Some(&b));
            item.downcast_ref::<gtk::ListItem>().unwrap().set_child(Some(&exp));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let exp = item.child().and_downcast::<gtk::TreeExpander>().unwrap();
            exp.set_list_row(item.item().and_downcast::<gtk::TreeListRow>().as_ref());
            let b = exp.child().unwrap();
            let image = b.first_child().and_downcast::<gtk::Image>().unwrap();
            let label = image.next_sibling().and_downcast::<gtk::Label>().unwrap();
            bind_updates(item, move |n| {
                let d = n.data();
                let icon = if d.is_dir {
                    "folder-symbolic".to_string()
                } else {
                    let (ct, _) = gio::content_type_guess(Some(&d.name), None);
                    gio::content_type_get_generic_icon_name(&ct)
                        .map(|s| format!("{s}-symbolic"))
                        .unwrap_or_else(|| "text-x-generic-symbolic".into())
                };
                image.set_icon_name(Some(&icon));
                label.set_text(&d.name);
                label.set_tooltip_text(Some(&d.path));
            });
        });
        factory.connect_unbind(|_, item| unbind_updates(item.downcast_ref().unwrap()));
        let name_col = gtk::ColumnViewColumn::new(Some("Nome"), Some(factory));
        name_col.set_expand(true);
        name_col.set_resizable(true);
        name_col.set_sorter(Some(&sorter(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()))));
        self.view.append_column(&name_col);

        self.view.append_column(&simple_column(
            "Tamanho", 100, true, |d| format::size(d.size), |a, b| a.size.cmp(&b.size),
        ));

        // Progresso
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let bar = gtk::ProgressBar::builder().hexpand(true).valign(gtk::Align::Center).build();
            bar.add_css_class("cell-progress");
            b.append(&bar);
            let l = gtk::Label::builder().xalign(1.0).width_chars(6).build();
            l.add_css_class("numeric");
            l.add_css_class("caption");
            b.append(&l);
            item.downcast_ref::<gtk::ListItem>().unwrap().set_child(Some(&b));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let bar = item.child().unwrap().first_child().and_downcast::<gtk::ProgressBar>().unwrap();
            let label = bar.next_sibling().and_downcast::<gtk::Label>().unwrap();
            bind_updates(item, move |n| {
                let f = fraction(&n.data());
                bar.set_fraction(f);
                label.set_text(&format::percent(f));
            });
        });
        factory.connect_unbind(|_, item| unbind_updates(item.downcast_ref().unwrap()));
        let col = gtk::ColumnViewColumn::new(Some("Progresso"), Some(factory));
        col.set_fixed_width(150);
        col.set_resizable(true);
        col.set_sorter(Some(&sorter(|a, b| fraction(a).total_cmp(&fraction(b)))));
        if !self.local {
            self.view.append_column(&col);
        }

        // Baixar (caixa de marcar)
        let factory = gtk::SignalListItemFactory::new();
        let weak = Rc::downgrade(self);
        factory.connect_setup(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let check = gtk::CheckButton::builder().halign(gtk::Align::Center).build();
            let weak_item = item.downgrade();
            let weak = weak.clone();
            let h = check.connect_toggled(move |c| {
                let (Some(this), Some(item)) = (weak.upgrade(), weak_item.upgrade()) else { return };
                let Some(node) = node_of(&item) else { return };
                let indices = node.data().indices.clone();
                this.emit(FileChange::Wanted(indices, c.is_active()));
            });
            unsafe { check.set_data(TOGGLE_KEY, h) };
            item.set_child(Some(&check));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let check = item.child().and_downcast::<gtk::CheckButton>().unwrap();
            bind_updates(item, move |n| {
                let w = n.data().wanted;
                // Atualiza sem disparar o "toggled" (que mandaria um comando ao servidor).
                let h = unsafe { check.data::<glib::SignalHandlerId>(TOGGLE_KEY).map(|p| p.as_ref()) };
                if let Some(h) = h {
                    check.block_signal(h);
                }
                check.set_inconsistent(w == Wanted::Mixed);
                check.set_active(w == Wanted::Yes);
                if let Some(h) = h {
                    check.unblock_signal(h);
                }
            });
        });
        factory.connect_unbind(|_, item| unbind_updates(item.downcast_ref().unwrap()));
        let col = gtk::ColumnViewColumn::new(Some("Baixar"), Some(factory));
        col.set_fixed_width(70);
        self.view.append_column(&col);

        self.view.append_column(&simple_column(
            "Prioridade", 100, false,
            |d| priority_text(d.priority).into(),
            |a, b| a.priority.unwrap_or(0).cmp(&b.priority.unwrap_or(0)),
        ));
        self.view.sort_by_column(Some(&name_col), gtk::SortType::Ascending);

        // Clique direito: seleciona a linha sob o cursor (se preciso) e abre o menu.
        let gesture = gtk::GestureClick::builder().button(3).build();
        let weak = Rc::downgrade(self);
        gesture.connect_pressed(move |_, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            if let Some(pos) = this.row_at(x, y) {
                if !this.selection.is_selected(pos) {
                    this.selection.select_item(pos, true);
                }
            }
            if this.selection.selection().is_empty() {
                return;
            }
            this.menu.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
            this.menu.popup();
        });
        self.view.add_controller(gesture);
    }

    /// Descobre a posição da linha sob as coordenadas (relativas à ColumnView).
    fn row_at(&self, x: f64, y: f64) -> Option<u32> {
        let mut w = self.view.pick(x, y, gtk::PickFlags::DEFAULT)?;
        loop {
            // A célula de nome contém o TreeExpander com a TreeListRow.
            if let Some(exp) = w.downcast_ref::<gtk::TreeExpander>() {
                let row = exp.list_row()?;
                return (0..self.selection.n_items()).find(|&i| {
                    self.selection.item(i).and_downcast::<gtk::TreeListRow>().as_ref() == Some(&row)
                });
            }
            // Outras células: desce até achar o expander irmão na mesma linha.
            if w.css_name() == "row" {
                let mut c = w.first_child();
                while let Some(cell) = c {
                    if let Some(exp) = cell.first_child().and_downcast::<gtk::TreeExpander>() {
                        let row = exp.list_row()?;
                        return (0..self.selection.n_items()).find(|&i| {
                            self.selection.item(i).and_downcast::<gtk::TreeListRow>().as_ref() == Some(&row)
                        });
                    }
                    c = cell.next_sibling();
                }
                return None;
            }
            w = w.parent()?;
        }
    }

    fn selected_nodes(&self) -> Vec<FileNode> {
        let s = &self.selection;
        (0..s.n_items())
            .filter(|&i| s.is_selected(i))
            .filter_map(|i| s.item(i).and_downcast::<gtk::TreeListRow>())
            .filter_map(|r| r.item().and_downcast::<FileNode>())
            .collect()
    }

    fn selected_indices(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self.selected_nodes().iter().flat_map(|n| n.data().indices.clone()).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    fn build_actions(self: &Rc<Self>) {
        let group = gio::SimpleActionGroup::new();
        let add = |name: &str, f: Box<dyn Fn(&Rc<FilesTab>)>| {
            let a = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            a.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    f(&this);
                }
            });
            group.add_action(&a);
        };
        add("want", Box::new(|t| t.emit(FileChange::Wanted(t.selected_indices(), true))));
        add("skip", Box::new(|t| t.emit(FileChange::Wanted(t.selected_indices(), false))));
        add("priority-high", Box::new(|t| t.emit(FileChange::Priority(t.selected_indices(), 1))));
        add("priority-normal", Box::new(|t| t.emit(FileChange::Priority(t.selected_indices(), 0))));
        add("priority-low", Box::new(|t| t.emit(FileChange::Priority(t.selected_indices(), -1))));
        add("rename", Box::new(|t| t.rename_selected()));
        add("expand-all", Box::new(|t| t.set_all_expanded(true)));
        add("collapse-all", Box::new(|t| t.set_all_expanded(false)));
        self.view.insert_action_group("files", Some(&group));
    }

    fn set_all_expanded(&self, expanded: bool) {
        if expanded {
            let mut i = 0;
            while i < self.tree.n_items() {
                if let Some(row) = self.tree.row(i) {
                    row.set_expanded(true);
                }
                i += 1;
            }
        } else {
            for i in (0..self.tree.n_items()).rev() {
                if let Some(row) = self.tree.row(i) {
                    row.set_expanded(false);
                }
            }
        }
    }

    fn rename_selected(self: &Rc<Self>) {
        let nodes = self.selected_nodes();
        let [node] = nodes.as_slice() else { return };
        let (path, name) = {
            let d = node.data();
            (d.path.clone(), d.name.clone())
        };
        let entry = gtk::Entry::builder().text(&name).activates_default(true).hexpand(true).build();
        let dialog = adw::AlertDialog::new(Some("Renomear"), None);
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[("cancel", "Cancelar"), ("rename", "Renomear")]);
        dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("rename"));
        dialog.set_close_response("cancel");
        // Seleciona o nome sem a extensão, como os gerenciadores de arquivo fazem.
        let stem = name.rfind('.').filter(|&i| i > 0 && !node.data().is_dir).unwrap_or(name.len());
        entry.connect_map(move |e| e.select_region(0, stem as i32));

        let this = self.clone();
        glib::spawn_future_local(async move {

            let parent = this.window_parent.borrow().clone().unwrap_or_else(|| this.view.clone().upcast());
            if dialog.choose_future(Some(&parent)).await == "rename" {
                let new = entry.text().trim().to_string();
                if !new.is_empty() && new != name && !new.contains('/') {
                    this.emit(FileChange::Rename { path, name: new });
                }
            }
        });
    }

    pub fn clear(&self) {
        self.root.remove_all();
        self.nodes.borrow_mut().clear();
        *self.shown.borrow_mut() = (None, Vec::new());
    }

    /// Mostra os arquivos do torrent `id`. Só refaz a árvore quando o torrent
    /// ou os nomes mudam; nos outros casos atualiza os valores no lugar.
    pub fn update(&self, id: i64, files: &[TorrentFile], stats: &[FileStat]) {
        if self.building.get() {
            return;
        }
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        let rebuild = {
            let shown = self.shown.borrow();
            shown.0 != Some(id) || shown.1 != names
        };
        if rebuild {
            self.building.set(true);
            let same_torrent = self.shown.borrow().0 == Some(id);
            let roots = build_tree(files);
            for r in &roots {
                r.recompute(files, stats);
            }
            self.root.remove_all();
            self.root.extend_from_slice(&roots);
            // Torrent com uma pasta só: já abre ela.
            if roots.len() == 1 && !same_torrent {
                if let Some(row) = self.tree.row(0) {
                    row.set_expanded(true);
                }
            }
            *self.nodes.borrow_mut() = roots;
            *self.shown.borrow_mut() = (Some(id), names);
            self.building.set(false);
        } else {
            for r in self.nodes.borrow().iter() {
                r.recompute(files, stats);
            }
            if let Some(s) = self.view.sorter() {
                s.changed(gtk::SorterChange::Different);
            }
        }
    }

    pub fn set_dialog_parent(&self, w: &impl IsA<gtk::Widget>) {
        *self.window_parent.borrow_mut() = Some(w.clone().upcast());
    }
}

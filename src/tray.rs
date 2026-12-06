//! Ícone na bandeja do sistema (StatusNotifierItem via D-Bus).
//! No GNOME, só aparece com a extensão AppIndicator.

use ksni::menu::{CheckmarkItem, StandardItem};
use ksni::{MenuItem, ToolTip, TrayMethods};

use crate::runtime::spawn;

#[derive(Debug, Clone, Copy)]
pub enum TrayCmd {
    ToggleWindow,
    StartAll,
    PauseAll,
    AltSpeed(bool),
    Quit,
    /// A bandeja do sistema apareceu (true) ou sumiu (false).
    Visible(bool),
}

struct TrayImpl {
    tx: async_channel::Sender<TrayCmd>,
    tooltip: String,
    alt_speed: bool,
}

impl TrayImpl {
    fn send(&self, c: TrayCmd) {
        let _ = self.tx.try_send(c);
    }
}

impl ksni::Tray for TrayImpl {
    fn id(&self) -> String {
        "trremote".into()
    }
    fn title(&self) -> String {
        "TrRemote".into()
    }
    fn icon_name(&self) -> String {
        crate::APP_ID.into()
    }
    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "TrRemote".into(), description: self.tooltip.clone(), ..Default::default() }
    }
    fn watcher_online(&self) {
        self.send(TrayCmd::Visible(true));
    }
    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        self.send(TrayCmd::Visible(false));
        true // continua esperando a bandeja voltar
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayCmd::ToggleWindow);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Mostrar/ocultar janela".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::ToggleWindow)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Iniciar todos".into(),
                icon_name: "media-playback-start".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::StartAll)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Pausar todos".into(),
                icon_name: "media-playback-pause".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::PauseAll)),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Velocidade alternativa".into(),
                checked: self.alt_speed,
                activate: Box::new(|t: &mut Self| {
                    t.alt_speed = !t.alt_speed;
                    t.send(TrayCmd::AltSpeed(t.alt_speed));
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Sair".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|t: &mut Self| t.send(TrayCmd::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub struct Tray {
    handle: ksni::Handle<TrayImpl>,
}

impl Tray {
    /// Cria o ícone. `on_cmd` roda na thread do GTK. `on_ready` recebe o
    /// `Tray` (ou o erro, se não houver bandeja disponível).
    pub fn spawn(on_cmd: impl Fn(TrayCmd) + 'static, on_ready: impl FnOnce(Result<Tray, String>) + 'static) {
        let (tx, rx) = async_channel::unbounded();
        gtk::glib::spawn_future_local(async move {
            while let Ok(cmd) = rx.recv().await {
                on_cmd(cmd);
            }
        });
        let tray = TrayImpl { tx, tooltip: String::new(), alt_speed: false };
        spawn(async move { tray.spawn().await.map_err(|e| e.to_string()) }, move |res| {
            on_ready(res.map(|handle| Tray { handle }));
        });
    }

    pub fn update(&self, tooltip: String, alt_speed: bool) {
        let h = self.handle.clone();
        spawn(
            async move {
                h.update(move |t| {
                    t.tooltip = tooltip;
                    t.alt_speed = alt_speed;
                })
                .await;
            },
            |_| {},
        );
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.handle.shutdown();
    }
}

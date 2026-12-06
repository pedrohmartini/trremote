//! Preferências do servidor (session-get / session-set).

use adw::prelude::*;
use gtk::glib;
use serde_json::{Map, Value, json};

use super::binder::{Binder, enable_with, group, page};
use crate::runtime::spawn;
use crate::window::MainWindow;

fn as_widget(w: &impl IsA<gtk::Widget>) -> gtk::Widget {
    w.clone().upcast()
}

/// "HH:MM" ↔ minutos desde a meia-noite.
fn time_row(b: &Binder, title: &str, key: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(title).build();
    let mins = b.value(key).and_then(Value::as_i64).unwrap_or(0);
    row.set_text(&format!("{:02}:{:02}", mins / 60, mins % 60));
    let (b, key) = (b.clone(), key.to_string());
    row.connect_changed(move |r| {
        let text = r.text();
        let parsed = text.split_once(':').and_then(|(h, m)| {
            let (h, m): (i64, i64) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
            ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
        });
        match parsed {
            Some(v) => {
                r.remove_css_class("error");
                b.set(&key, json!(v));
            }
            None => r.add_css_class("error"),
        }
    });
    row
}

/// Dias da semana como máscara de bits (dom=1, seg=2, ... sáb=64).
fn days_row(b: &Binder) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title("Dias").build();
    let mask = b.value("alt-speed-time-day").and_then(Value::as_i64).unwrap_or(127);
    let bx = gtk::Box::builder().spacing(4).valign(gtk::Align::Center).build();
    bx.add_css_class("linked");
    let names = ["Dom", "Seg", "Ter", "Qua", "Qui", "Sex", "Sáb"];
    let buttons: Vec<gtk::ToggleButton> = names
        .iter()
        .enumerate()
        .map(|(i, n)| gtk::ToggleButton::builder().label(*n).active(mask & (1 << i) != 0).build())
        .collect();
    for btn in &buttons {
        bx.append(btn);
        let (b, all) = (b.clone(), buttons.clone());
        btn.connect_toggled(move |_| {
            let m: i64 = all.iter().enumerate().filter(|(_, t)| t.is_active()).map(|(i, _)| 1 << i).sum();
            b.set("alt-speed-time-day", json!(m));
        });
    }
    row.add_suffix(&bx);
    row
}

fn build(w: &MainWindow, values: Map<String, Value>) -> adw::PreferencesDialog {
    let b = Binder::new(values);
    let dialog = adw::PreferencesDialog::builder().title("Preferências do servidor").build();
    dialog.set_search_enabled(true);

    // ---- Geral ----
    let download_dir = b.entry("Pasta de download", "download-dir");
    let incomplete_on = b.switch("Usar pasta para downloads incompletos", None, "incomplete-dir-enabled");
    let incomplete_dir = b.entry("Pasta de incompletos", "incomplete-dir");
    enable_with(&incomplete_on, &incomplete_dir);
    let script_on = b.switch("Executar script ao concluir", None, "script-torrent-done-enabled");
    let script = b.entry("Script", "script-torrent-done-filename");
    enable_with(&script_on, &script);
    let general = page("Geral", "preferences-system-symbolic", &[
        group("Pastas", &[&as_widget(&download_dir), &as_widget(&incomplete_on), &as_widget(&incomplete_dir)]),
        group("Comportamento", &[
            &as_widget(&b.switch("Iniciar torrents adicionados", None, "start-added-torrents")),
            &as_widget(&b.switch("Mandar o .torrent original para a lixeira", None, "trash-original-torrent-files")),
            &as_widget(&b.switch("Adicionar \".part\" a arquivos incompletos", None, "rename-partial-files")),
            &as_widget(&b.spin("Cache (MiB)", "cache-size-mb", 0.0, 4096.0, 1.0, 0)),
        ]),
        group("Ao concluir", &[&as_widget(&script_on), &as_widget(&script)]),
    ]);

    // ---- Velocidade ----
    let down_on = b.switch("Limitar download", None, "speed-limit-down-enabled");
    let down = b.spin("Limite de download (kB/s)", "speed-limit-down", 0.0, 1e7, 10.0, 0);
    enable_with(&down_on, &down);
    let up_on = b.switch("Limitar upload", None, "speed-limit-up-enabled");
    let up = b.spin("Limite de upload (kB/s)", "speed-limit-up", 0.0, 1e7, 10.0, 0);
    enable_with(&up_on, &up);
    let alt_time_on = b.switch("Ativar automaticamente por horário", None, "alt-speed-time-enabled");
    let alt_begin = time_row(&b, "Início (HH:MM)", "alt-speed-time-begin");
    let alt_end = time_row(&b, "Fim (HH:MM)", "alt-speed-time-end");
    let alt_days = days_row(&b);
    for wdg in [alt_begin.upcast_ref::<gtk::Widget>(), alt_end.upcast_ref(), alt_days.upcast_ref()] {
        enable_with(&alt_time_on, wdg);
    }
    let ratio_on = b.switch("Parar de semear ao atingir a proporção", None, "seedRatioLimited");
    let ratio = b.spin("Proporção", "seedRatioLimit", 0.0, 1000.0, 0.1, 2);
    enable_with(&ratio_on, &ratio);
    let idle_on = b.switch("Parar de semear se ficar inativo", None, "idle-seeding-limit-enabled");
    let idle = b.spin("Minutos inativo", "idle-seeding-limit", 1.0, 1e6, 1.0, 0);
    enable_with(&idle_on, &idle);
    let speed = page("Velocidade", "power-profile-balanced-symbolic", &[
        group("Limites", &[&as_widget(&down_on), &as_widget(&down), &as_widget(&up_on), &as_widget(&up)]),
        group("Velocidade alternativa", &[
            &as_widget(&b.switch("Ativa agora", None, "alt-speed-enabled")),
            &as_widget(&b.spin("Download alternativo (kB/s)", "alt-speed-down", 0.0, 1e7, 10.0, 0)),
            &as_widget(&b.spin("Upload alternativo (kB/s)", "alt-speed-up", 0.0, 1e7, 10.0, 0)),
            &as_widget(&alt_time_on),
            &as_widget(&alt_begin),
            &as_widget(&alt_end),
            &as_widget(&alt_days),
        ]),
        group("Semeadura", &[&as_widget(&ratio_on), &as_widget(&ratio), &as_widget(&idle_on), &as_widget(&idle)]),
    ]);

    // ---- Rede ----
    let port_test = adw::ActionRow::builder().title("Teste de porta").subtitle("Verifica se a porta está aberta para a internet").build();
    let port_btn = gtk::Button::builder().label("Testar").valign(gtk::Align::Center).build();
    port_test.add_suffix(&port_btn);
    {
        let (w, row) = (w.clone(), port_test.clone());
        port_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            row.set_subtitle("Testando…");
            let c = w.client();
            let (btn, row) = (btn.clone(), row.clone());
            spawn(async move { c.port_test().await }, move |res| {
                btn.set_sensitive(true);
                row.set_subtitle(&match res {
                    Ok(true) => "A porta está aberta".to_string(),
                    Ok(false) => "A porta está fechada".to_string(),
                    Err(e) => format!("Erro: {e}"),
                });
            });
        });
    }
    let blocklist_on = b.switch("Usar lista de bloqueio", None, "blocklist-enabled");
    let blocklist_url = b.entry("URL da lista de bloqueio", "blocklist-url");
    enable_with(&blocklist_on, &blocklist_url);
    let size = b.value("blocklist-size").and_then(Value::as_i64).unwrap_or(0);
    let blocklist_update = adw::ActionRow::builder()
        .title("Atualizar lista")
        .subtitle(format!("{size} regras carregadas"))
        .build();
    let bl_btn = gtk::Button::builder().label("Atualizar").valign(gtk::Align::Center).build();
    blocklist_update.add_suffix(&bl_btn);
    enable_with(&blocklist_on, &blocklist_update);
    {
        let (w, row) = (w.clone(), blocklist_update.clone());
        bl_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            row.set_subtitle("Atualizando…");
            let c = w.client();
            let (btn, row) = (btn.clone(), row.clone());
            spawn(async move { c.blocklist_update().await }, move |res| {
                btn.set_sensitive(true);
                row.set_subtitle(&match res {
                    Ok(n) => format!("{n} regras carregadas"),
                    Err(e) => format!("Erro: {e}"),
                });
            });
        });
    }
    let network = page("Rede", "preferences-system-network-symbolic", &[
        group("Porta", &[
            &as_widget(&b.spin("Porta para peers", "peer-port", 1.0, 65535.0, 1.0, 0)),
            &as_widget(&b.switch("Porta aleatória ao iniciar", None, "peer-port-random-on-start")),
            &as_widget(&b.switch("Redirecionar porta (UPnP / NAT-PMP)", None, "port-forwarding-enabled")),
            &as_widget(&port_test),
        ]),
        group("Peers", &[
            &as_widget(&b.combo("Criptografia", "encryption", &[
                (json!("required"), "Obrigatória"),
                (json!("preferred"), "Preferida"),
                (json!("tolerated"), "Tolerada"),
            ])),
            &as_widget(&b.spin("Limite global de peers", "peer-limit-global", 1.0, 65535.0, 1.0, 0)),
            &as_widget(&b.spin("Limite de peers por torrent", "peer-limit-per-torrent", 1.0, 65535.0, 1.0, 0)),
        ]),
        group("Protocolo", &[
            &as_widget(&b.switch("Troca de peers (PEX)", None, "pex-enabled")),
            &as_widget(&b.switch("Tabela de hash distribuída (DHT)", None, "dht-enabled")),
            &as_widget(&b.switch("Descoberta de peers locais (LPD)", None, "lpd-enabled")),
            &as_widget(&b.switch("µTP", None, "utp-enabled")),
        ]),
        group("Lista de bloqueio", &[&as_widget(&blocklist_on), &as_widget(&blocklist_url), &as_widget(&blocklist_update)]),
    ]);

    // ---- Filas ----
    let dq_on = b.switch("Limitar downloads simultâneos", None, "download-queue-enabled");
    let dq = b.spin("Downloads simultâneos", "download-queue-size", 1.0, 1000.0, 1.0, 0);
    enable_with(&dq_on, &dq);
    let sq_on = b.switch("Limitar uploads simultâneos", None, "seed-queue-enabled");
    let sq = b.spin("Uploads simultâneos", "seed-queue-size", 1.0, 1000.0, 1.0, 0);
    enable_with(&sq_on, &sq);
    let stall_on = b.switch("Ignorar torrents parados na fila", None, "queue-stalled-enabled");
    let stall = b.spin("Considerar parado após (minutos)", "queue-stalled-minutes", 1.0, 10000.0, 1.0, 0);
    enable_with(&stall_on, &stall);
    let queues = page("Filas", "view-list-symbolic", &[group("Filas", &[
        &as_widget(&dq_on), &as_widget(&dq), &as_widget(&sq_on), &as_widget(&sq),
        &as_widget(&stall_on), &as_widget(&stall),
    ])]);

    for p in [general, speed, network, queues] {
        dialog.add(&p);
    }

    // Ao fechar, envia só o que mudou.
    let w = w.clone();
    dialog.connect_closed(move |_| {
        let changes = b.changes();
        if changes.is_empty() {
            return;
        }
        let c = w.client();
        let w2 = w.clone();
        spawn(async move { c.session_set(Value::Object(changes)).await }, move |res| {
            match res {
                Ok(()) => w2.toast("Preferências do servidor salvas"),
                Err(e) => w2.toast(&format!("Não foi possível salvar: {e}")),
            }
            w2.refresh_session();
        });
    });
    dialog
}

pub fn show(w: &MainWindow) {
    let c = w.client();
    let w = w.clone();
    spawn(async move { c.call::<Value>("session-get", Value::Null).await }, move |res| match res {
        Ok(Value::Object(map)) => {
            let dialog = build(&w, map);
            glib::idle_add_local_once(move || dialog.present(Some(&w.window())));
        }
        Ok(_) => w.toast("Resposta inesperada do servidor"),
        Err(e) => w.toast(&format!("Não foi possível ler as preferências: {e}")),
    });
}

//! Formatação de valores para exibição.

use std::sync::OnceLock;

use gtk::glib;

/// Separador decimal do idioma do sistema (o mesmo que o GLib usa nos tamanhos).
fn decimal_sep() -> char {
    static SEP: OnceLock<char> = OnceLock::new();
    *SEP.get_or_init(|| if glib::format_size(1500).contains(',') { ',' } else { '.' })
}

fn localize(s: String) -> String {
    if decimal_sep() == '.' { s } else { s.replace('.', ",") }
}

pub fn size(bytes: i64) -> String {
    if bytes < 0 {
        return String::new();
    }
    glib::format_size(bytes as u64).to_string()
}

/// Velocidade; vazio quando zero (como o original faz na lista).
pub fn speed(bytes: i64) -> String {
    if bytes <= 0 { String::new() } else { speed_always(bytes) }
}

pub fn speed_always(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B/s".into();
    }
    format!("{}/s", size(bytes))
}

pub fn eta(secs: i64) -> String {
    if secs < 0 {
        return String::new();
    }
    let (d, h, m, s) = (secs / 86400, secs % 86400 / 3600, secs % 3600 / 60, secs % 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

pub fn date(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    glib::DateTime::from_unix_local(ts)
        .and_then(|d| d.format("%d/%m/%Y %H:%M"))
        .map(|s| s.to_string())
        .unwrap_or_default()
}

pub fn ratio(r: f64) -> String {
    if r == -2.0 {
        "∞".into()
    } else if r < 0.0 {
        String::new()
    } else {
        localize(format!("{r:.2}"))
    }
}

pub fn count_gt_zero(n: i64) -> String {
    if n > 0 { n.to_string() } else { String::new() }
}

pub fn percent(fraction: f64) -> String {
    if fraction >= 1.0 {
        "100%".into()
    } else {
        // Trunca (99,96% vira 99,9%, não 100,0%).
        let pct = (fraction.max(0.0) * 1000.0).floor() / 10.0;
        localize(format!("{pct:.1}%"))
    }
}

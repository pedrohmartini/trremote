//! Gráfico de velocidade (download e upload nos últimos minutos), desenhado com Cairo.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::cairo;
use gtk::prelude::*;

use crate::format;

/// Cores do GNOME (azul e verde) que funcionam nos temas claro e escuro.
const DOWN: (f64, f64, f64) = (0.208, 0.518, 0.894); // #3584e4
const UP: (f64, f64, f64) = (0.180, 0.761, 0.494); // #2ec27e
const WINDOW: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy)]
struct Sample {
    at: Instant,
    down: f64,
    up: f64,
}

pub struct SpeedGraph {
    pub widget: gtk::Box,
    area: gtk::DrawingArea,
    samples: Rc<RefCell<VecDeque<Sample>>>,
    down_label: gtk::Label,
    up_label: gtk::Label,
}

/// Arredonda para cima até 1, 2 ou 5 × 10ⁿ (escala "bonita" do eixo).
pub fn nice_ceiling(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let exp = 10f64.powf(v.log10().floor());
    let m = v / exp;
    let n = if m <= 1.0 {
        1.0
    } else if m <= 2.0 {
        2.0
    } else if m <= 5.0 {
        5.0
    } else {
        10.0
    };
    n * exp
}

fn legend_item(rgb: (f64, f64, f64), title: &str, value: &gtk::Label) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let dot = gtk::Label::new(None);
    dot.set_markup(&format!(
        "<span foreground=\"#{:02x}{:02x}{:02x}\">●</span>",
        (rgb.0 * 255.0) as u8,
        (rgb.1 * 255.0) as u8,
        (rgb.2 * 255.0) as u8
    ));
    b.append(&dot);
    let t = gtk::Label::new(Some(title));
    t.add_css_class("dim-label");
    b.append(&t);
    value.add_css_class("numeric");
    b.append(value);
    b
}

impl SpeedGraph {
    pub fn new() -> Self {
        let samples: Rc<RefCell<VecDeque<Sample>>> = Rc::default();
        let area = gtk::DrawingArea::builder().hexpand(true).vexpand(true).content_height(140).build();
        let s = samples.clone();
        area.set_draw_func(move |area, cr, w, h| {
            let fg = area.color();
            let fg = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
            let _ = draw(cr, w as f64, h as f64, fg, Instant::now(), &s.borrow());
        });

        let down_label = gtk::Label::new(Some("—"));
        let up_label = gtk::Label::new(Some("—"));
        let legend = gtk::Box::builder().spacing(18).build();
        legend.append(&legend_item(DOWN, "Download", &down_label));
        legend.append(&legend_item(UP, "Upload", &up_label));
        let span = gtk::Label::builder().label("últimos 10 min").hexpand(true).xalign(1.0).build();
        span.add_css_class("dim-label");
        span.add_css_class("caption");
        legend.append(&span);

        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(12)
            .margin_end(12)
            .build();
        widget.append(&legend);
        widget.append(&area);
        Self { widget, area, samples, down_label, up_label }
    }

    /// Acrescenta uma medição (bytes/s).
    pub fn push(&self, down: i64, up: i64) {
        let now = Instant::now();
        let mut s = self.samples.borrow_mut();
        s.push_back(Sample { at: now, down: down.max(0) as f64, up: up.max(0) as f64 });
        // Guarda um pouco além da janela para a linha entrar pela borda esquerda.
        while s.front().is_some_and(|x| now.duration_since(x.at) > WINDOW + Duration::from_secs(30)) {
            s.pop_front();
        }
        drop(s);
        self.down_label.set_text(&format::speed_always(down));
        self.up_label.set_text(&format::speed_always(up));
        self.area.queue_draw();
    }

    pub fn clear(&self) {
        self.samples.borrow_mut().clear();
        self.down_label.set_text("—");
        self.up_label.set_text("—");
        self.area.queue_draw();
    }
}

fn draw(
    cr: &cairo::Context,
    w: f64,
    h: f64,
    (fr, fgc, fb): (f64, f64, f64),
    now: Instant,
    samples: &VecDeque<Sample>,
) -> Result<(), cairo::Error> {
    let (x0, x1, y0, y1) = (0.0, w, 6.0, h - 18.0);
    if y1 <= y0 + 10.0 {
        return Ok(());
    }
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
    cr.set_font_size(10.0);

    let max = nice_ceiling(samples.iter().map(|s| s.down.max(s.up)).fold(10_000.0, f64::max));

    // Grade e rótulos do eixo de velocidade.
    for i in 1..=4 {
        let frac = i as f64 / 4.0;
        let y = (y1 - frac * (y1 - y0)).round() + 0.5;
        cr.set_source_rgba(fr, fgc, fb, 0.10);
        cr.set_line_width(1.0);
        cr.move_to(x0, y);
        cr.line_to(x1, y);
        cr.stroke()?;
        cr.set_source_rgba(fr, fgc, fb, 0.55);
        cr.move_to(x0 + 4.0, y + 12.0);
        cr.show_text(&format::speed_always((max * frac) as i64))?;
    }
    cr.set_source_rgba(fr, fgc, fb, 0.25);
    cr.move_to(x0, y1.round() + 0.5);
    cr.line_to(x1, y1.round() + 0.5);
    cr.stroke()?;

    // Eixo do tempo.
    cr.set_source_rgba(fr, fgc, fb, 0.55);
    for (label, frac) in [("-10 min", 0.0), ("-5 min", 0.5), ("agora", 1.0)] {
        let ext = cr.text_extents(label)?;
        let x = (x0 + frac * (x1 - x0) - ext.width() * frac).clamp(x0, x1 - ext.width());
        cr.move_to(x, h - 4.0);
        cr.show_text(label)?;
    }

    if samples.len() < 2 {
        let msg = "Aguardando dados…";
        let ext = cr.text_extents(msg)?;
        cr.move_to((w - ext.width()) / 2.0, (y0 + y1) / 2.0);
        cr.show_text(msg)?;
        return Ok(());
    }

    let x_of = |s: &Sample| x1 - now.duration_since(s.at).as_secs_f64() / WINDOW.as_secs_f64() * (x1 - x0);
    let y_of = |v: f64| y1 - (v / max).min(1.0) * (y1 - y0);

    cr.save()?;
    cr.rectangle(x0, y0 - 2.0, x1 - x0, y1 - y0 + 2.0);
    cr.clip();
    for (rgb, pick) in [(UP, (|s: &Sample| s.up) as fn(&Sample) -> f64), (DOWN, |s: &Sample| s.down)] {
        let first = samples.front().unwrap();
        cr.move_to(x_of(first), y_of(pick(first)));
        for s in samples.iter().skip(1) {
            cr.line_to(x_of(s), y_of(pick(s)));
        }
        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 1.0);
        cr.set_line_width(2.0);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.stroke_preserve()?;
        let last = samples.back().unwrap();
        cr.line_to(x_of(last), y1);
        cr.line_to(x_of(first), y1);
        cr.close_path();
        cr.set_source_rgba(rgb.0, rgb.1, rgb.2, 0.15);
        cr.fill()?;
    }
    cr.restore()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Desenha uma subida de download e um upload constante e confere os pixels.
    #[test]
    fn draws_lines() {
        let now = Instant::now();
        let base = now - Duration::from_secs(300);
        let samples: VecDeque<Sample> = (0..=100)
            .map(|i| Sample {
                at: base + Duration::from_secs(i * 3),
                down: i as f64 * 20_000.0, // até 2 MB/s
                up: 500_000.0,
            })
            .collect();
        let (w, h) = (600, 240);
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&surface).unwrap();
            draw(&cr, w as f64, h as f64, (1.0, 1.0, 1.0), now, &samples).unwrap();
        }
        let stride = surface.stride() as usize;
        let data = surface.take_data().unwrap();
        if let Ok(path) = std::env::var("TRR_GRAPH_PNG") {
            // Fundo escuro para ver as linhas como no tema escuro.
            let mut rgba = data.to_vec();
            for p in rgba.chunks_mut(4) {
                let a = p[3] as u32;
                for c in &mut p[..3] {
                    *c = (*c as u32 + (36 * (255 - a)) / 255) as u8;
                }
                p[3] = 255;
            }
            let bytes = gtk::glib::Bytes::from_owned(rgba);
            let tex = gtk::gdk::MemoryTexture::new(w, h, gtk::gdk::MemoryFormat::B8g8r8a8Premultiplied, &bytes, stride);
            tex.save_to_png(path).unwrap();
        }
        // ARGB32 little-endian: B, G, R, A.
        let px = |x: usize, y: usize| {
            let i = y * stride + x * 4;
            (data[i + 2], data[i + 1], data[i], data[i + 3])
        };
        let is_blue = |(r, g, b, a): (u8, u8, u8, u8)| a > 200 && b > 180 && r < 120;
        let is_green = |(r, g, b, a): (u8, u8, u8, u8)| a > 200 && g > 150 && r < 120 && b < 160;
        // Download no fim chega a 2 MB/s = topo da escala (2 MB/s): azul perto do topo, à direita.
        assert!((0..30).any(|y| is_blue(px(w as usize - 2, 6 + y))), "linha azul não encontrada no topo");
        // Upload de 0,5 MB/s em escala de 2 MB/s: verde a ~1/4 da altura útil, no meio.
        let y_up = (h as f64 - 18.0) - 0.25 * (h as f64 - 24.0);
        assert!((0..6).any(|d| is_green(px(450, y_up as usize - 3 + d))), "linha verde fora do lugar");
        // Antes do primeiro ponto (metade esquerda), nada desenhado.
        assert!(!is_blue(px(100, 200)) && !is_green(px(100, 200)));
    }

    #[test]
    fn nice_scale() {
        assert_eq!(nice_ceiling(10_000.0), 10_000.0);
        assert_eq!(nice_ceiling(12_000.0), 20_000.0);
        assert_eq!(nice_ceiling(3_100_000.0), 5_000_000.0);
        assert_eq!(nice_ceiling(7_000.0), 10_000.0);
        assert_eq!(nice_ceiling(0.0), 1.0);
    }
}

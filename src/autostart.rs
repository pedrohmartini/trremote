//! Início automático com a sessão: grava (ou remove) o atalho em
//! `~/.config/autostart/`, o padrão XDG que GNOME, KDE, Xfce e Cinnamon respeitam.

use std::path::{Path, PathBuf};

use gtk::glib;

use crate::APP_ID;

/// Argumento que o atalho passa para o app começar sem mostrar a janela.
pub const BACKGROUND_ARG: &str = "--background";

fn dir() -> PathBuf {
    glib::user_config_dir().join("autostart")
}

/// Aspas do campo `Exec` da especificação Desktop Entry.
fn quote_exec(path: &str) -> String {
    if path.chars().any(|c| " \t\n\"'\\><~|&;$*?#()`%".contains(c)) {
        let escaped: String = path
            .chars()
            .flat_map(|c| match c {
                '"' | '`' | '$' | '\\' => vec!['\\', c],
                '%' => vec!['%', '%'],
                c => vec![c],
            })
            .collect();
        format!("\"{escaped}\"")
    } else {
        path.to_string()
    }
}

fn entry(exe: &str, hidden: bool) -> String {
    let arg = if hidden { format!(" {BACKGROUND_ARG}") } else { String::new() };
    format!(
        "[Desktop Entry]\nType=Application\nName=TrRemote\nComment=Controle um servidor Transmission\n\
         Exec={}{arg}\nIcon={APP_ID}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        quote_exec(exe)
    )
}

fn apply_in(dir: &Path, exe: &str, enabled: bool, hidden: bool) -> std::io::Result<()> {
    let file = dir.join(format!("{APP_ID}.desktop"));
    if enabled {
        std::fs::create_dir_all(dir)?;
        std::fs::write(file, entry(exe, hidden))
    } else {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Liga ou desliga o início com a sessão. `hidden` abre direto na bandeja.
pub fn apply(enabled: bool, hidden: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    apply_in(&dir(), &exe.to_string_lossy(), enabled, hidden).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grava_e_remove_o_atalho() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("autostart").join(format!("{APP_ID}.desktop"));
        apply_in(&d.path().join("autostart"), "/usr/bin/trr", true, true).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("Exec=/usr/bin/trr --background\n"));
        apply_in(&d.path().join("autostart"), "/usr/bin/trr", true, false).unwrap();
        assert!(std::fs::read_to_string(&file).unwrap().contains("Exec=/usr/bin/trr\n"));
        apply_in(&d.path().join("autostart"), "/usr/bin/trr", false, false).unwrap();
        assert!(!file.exists());
        // Remover o que não existe não é erro.
        apply_in(&d.path().join("autostart"), "/usr/bin/trr", false, false).unwrap();
    }

    #[test]
    fn caminho_com_espaco_vai_entre_aspas() {
        assert_eq!(quote_exec("/home/a b/trr"), "\"/home/a b/trr\"");
        assert_eq!(quote_exec("/usr/bin/trr"), "/usr/bin/trr");
    }
}

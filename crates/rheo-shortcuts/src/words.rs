use rheo_config::Action;
use rheo_input::{Chord, Key};
use rheo_ipc::Request;
use rheo_layout::Layout;
use rheo_render::Language;
use rheo_search::commands;

/// What a shortcut is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Rheo itself.
    Rheo,
    /// Open something.
    Programs,
    /// The window in use, and how windows are arranged.
    Window,
    /// Go to another window.
    Focus,
    /// Go to another workspace.
    Workspaces,
    /// Send a window to another workspace.
    Send,
}

impl Group {
    /// Every group, in the order in which they are shown.
    pub const ALL: [Self; 6] = [
        Self::Rheo,
        Self::Programs,
        Self::Window,
        Self::Focus,
        Self::Workspaces,
        Self::Send,
    ];

    /// Its name.
    pub fn name(self, language: Language) -> &'static str {
        let (english, spanish) = match self {
            Self::Rheo => ("Rheo", "Rheo"),
            Self::Programs => ("Programs", "Programas"),
            Self::Window => ("Window", "Ventana"),
            Self::Focus => ("Focus", "Foco"),
            Self::Workspaces => ("Workspaces", "Workspaces"),
            Self::Send => ("Send to", "Enviar a"),
        };
        match language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }
}

/// What an action does, and what it is about.
pub fn describe(action: &Action, language: Language) -> (Group, String) {
    let say = |english: &str, spanish: &str| match language {
        Language::English => english.to_owned(),
        Language::Spanish => spanish.to_owned(),
    };
    let request = match action {
        Action::Browser => {
            let text = say("Open the browser", "Abrir el navegador");
            return (Group::Programs, text);
        }
        Action::Run { program, .. } => {
            let file = program.rsplit(['\\', '/']).next().unwrap_or(program);
            let name = match file.to_ascii_lowercase().as_str() {
                "wt.exe" => say("the terminal", "el terminal"),
                "explorer.exe" => say("File Explorer", "el Explorador de archivos"),
                _ => file.to_owned(),
            };
            let open = say("Open", "Abrir");
            return (Group::Programs, format!("{open} {name}"));
        }
        Action::Command(request) => request,
    };
    let group = match request {
        Request::Focus { .. } => Group::Focus,
        Request::ShowWorkspace { .. } | Request::CycleWorkspace { .. } => Group::Workspaces,
        Request::MoveToWorkspace { .. } => Group::Send,
        Request::Move { .. }
        | Request::Resize { .. }
        | Request::ResetSizes
        | Request::ToggleFloating
        | Request::ToggleMaximized
        | Request::Close
        | Request::SetLayout { .. }
        | Request::NextLayout
        | Request::Tiling { .. } => Group::Window,
        _ => Group::Rheo,
    };
    if *request == Request::Launcher {
        return (group, say("Open the launcher", "Abrir el lanzador"));
    }
    let layouts = Layout::ALL.map(Layout::name);
    let mut all = commands(&layouts).into_iter();
    let text = match all.find(|command| command.request == *request) {
        Some(command) => match language {
            Language::English => command.english,
            Language::Spanish => command.spanish,
        },
        None => say("Change a setting", "Cambiar un ajuste"),
    };
    (group, text)
}

/// A key as it is written on the keyboard.
pub fn key_text(key: Key, language: Language) -> String {
    let name = key.to_string();
    let (english, spanish) = match name.as_str() {
        "left" => ("←", "←"),
        "up" => ("↑", "↑"),
        "right" => ("→", "→"),
        "down" => ("↓", "↓"),
        "space" => ("Space", "Espacio"),
        "enter" => ("Enter", "Enter"),
        "escape" => ("Esc", "Esc"),
        "tab" => ("Tab", "Tab"),
        "backspace" => ("Backspace", "Retroceso"),
        "pageup" => ("Page Up", "Re Pág"),
        "pagedown" => ("Page Down", "Av Pág"),
        "home" => ("Home", "Inicio"),
        "end" => ("End", "Fin"),
        "insert" => ("Insert", "Insert"),
        "delete" => ("Delete", "Supr"),
        _ => return name.to_uppercase(),
    };
    match language {
        Language::English => english.into(),
        Language::Spanish => spanish.into(),
    }
}

/// A shortcut as a person would write it.
pub fn chord_text(chord: Chord, language: Language) -> String {
    let shift = match language {
        Language::English => "Shift",
        Language::Spanish => "Mayús",
    };
    let held = chord.modifiers;
    let mut parts: Vec<String> = [
        (held.logo, "SUPER"),
        (held.ctrl, "Ctrl"),
        (held.alt, "Alt"),
        (held.shift, shift),
    ]
    .into_iter()
    .filter(|(held, _)| *held)
    .map(|(_, name)| name.to_owned())
    .collect();
    parts.push(key_text(chord.key, language));
    parts.join(" + ")
}

/// What Windows does with a shortcut of SUPER when Rheo does not take it.
/// Only those of common use.
///
/// <https://support.microsoft.com/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec>
pub fn used_by_windows(chord: Chord, language: Language) -> Option<&'static str> {
    let name = chord.to_string();
    let (english, spanish) = match name.strip_prefix("super+")? {
        "a" => ("quick settings", "ajustes rápidos"),
        "d" => ("show the desktop", "mostrar el escritorio"),
        "e" => ("File Explorer", "Explorador de archivos"),
        "g" => ("Game Bar", "barra de juegos"),
        "h" => ("voice typing", "dictado por voz"),
        "i" => ("Windows Settings", "Configuración"),
        "k" => ("cast the screen", "proyectar en otra pantalla"),
        "m" => ("minimize everything", "minimizar todo"),
        "n" => ("notifications and calendar", "notificaciones y calendario"),
        "p" => ("project to a screen", "elegir pantallas"),
        "q" | "s" => ("search", "buscar"),
        "r" => ("Run", "Ejecutar"),
        "t" => ("go through the taskbar", "recorrer la barra de tareas"),
        "u" => ("accessibility", "accesibilidad"),
        "v" => ("clipboard history", "historial del portapapeles"),
        "w" => ("widgets", "widgets"),
        "x" => ("menu of the Start button", "menú del botón Inicio"),
        "z" => ("snap layouts", "diseños de acople"),
        "tab" => ("task view", "vista de tareas"),
        "space" => ("change the input language", "cambiar el idioma del teclado"),
        "shift+s" => ("take a screenshot", "recortar la pantalla"),
        "shift+left" | "shift+right" => (
            "move the window to another monitor",
            "llevar la ventana a otro monitor",
        ),
        "left" | "right" | "up" | "down" => ("snap the window", "acoplar la ventana"),
        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "0" => (
            "open that program of the taskbar",
            "abrir ese programa de la barra",
        ),
        _ => return None,
    };
    Some(match language {
        Language::English => english,
        Language::Spanish => spanish,
    })
}

#[cfg(test)]
mod tests {
    use rheo_config::Keyboard;

    use super::*;

    #[test]
    fn every_usual_shortcut_has_its_own_words() {
        for language in [Language::English, Language::Spanish] {
            let all = Keyboard::default().bindings().unwrap();
            let mut texts = Vec::new();
            for binding in all.values() {
                let (_, text) = describe(&binding.action, language);
                assert!(text != "Change a setting" && text != "Cambiar un ajuste");
                texts.push(text);
            }
            let count = texts.len();
            texts.sort();
            texts.dedup();
            assert_eq!(texts.len(), count);
        }
    }

    #[test]
    fn shortcuts_are_written_as_on_the_keyboard() {
        let text = |name: &str| chord_text(name.parse().unwrap(), Language::Spanish);
        assert_eq!(text("shift+super+left"), "SUPER + Mayús + ←");
        assert_eq!(text("ctrl+alt+f5"), "Ctrl + Alt + F5");
        let used = |name: &str| used_by_windows(name.parse().unwrap(), Language::Spanish);
        assert_eq!(used("super+v"), Some("historial del portapapeles"));
        assert_eq!(used("ctrl+v"), None);
        assert_eq!(used("super+ctrl+v"), None);
    }
}

use rheo_ipc::{Direction, Request, Resize};

/// Something Rheo can do, with the texts that find it.
pub struct Command {
    /// Title in Spanish.
    pub spanish: String,
    /// Title in English.
    pub english: String,
    /// Other ways of calling it, in both languages.
    pub keywords: &'static [&'static str],
    /// What to ask the engine.
    pub request: Request,
}

/// Every action the engine accepts. Questions such as `status` are left out:
/// their answer has to be shown somewhere.
///
/// `layouts` are the names of the available layouts, as the engine lists them
/// in answer to [`Request::Layouts`].
pub fn commands<S: AsRef<str>>(layouts: &[S]) -> Vec<Command> {
    let mut commands = Vec::new();
    let mut add = |spanish: &str, english: &str, keywords, request| {
        commands.push(Command {
            spanish: spanish.into(),
            english: english.into(),
            keywords,
            request,
        });
    };

    for number in 1..=9 {
        add(
            &format!("Ir al workspace {number}"),
            &format!("Go to workspace {number}"),
            &["espacio de trabajo", "escritorio"],
            Request::ShowWorkspace { number },
        );
    }
    for number in 1..=9 {
        add(
            &format!("Enviar la ventana al workspace {number}"),
            &format!("Send the window to workspace {number}"),
            &["mover al espacio de trabajo", "move to workspace"],
            Request::MoveToWorkspace { number },
        );
    }
    add(
        "Workspace siguiente con ventanas",
        "Next workspace with windows",
        &["próximo espacio de trabajo"],
        Request::CycleWorkspace { forward: true },
    );
    add(
        "Workspace anterior con ventanas",
        "Previous workspace with windows",
        &["espacio de trabajo anterior"],
        Request::CycleWorkspace { forward: false },
    );

    for (everywhere, spanish, english) in [
        (false, "", ""),
        (true, " en todos los monitores", " on every monitor"),
    ] {
        for name in layouts {
            let name = name.as_ref();
            add(
                &format!("Layout {name}{spanish}"),
                &format!("Layout {name}{english}"),
                layout_keywords(name),
                Request::SetLayout {
                    name: name.into(),
                    everywhere,
                },
            );
        }
    }
    add(
        "Layout siguiente",
        "Next layout",
        &["cambiar layout", "change layout", "distribución siguiente"],
        Request::NextLayout,
    );

    add(
        "Activar el tiling",
        "Turn tiling on",
        &["mosaico", "organizar ventanas", "arrange windows", "enable"],
        Request::Tiling { enabled: true },
    );
    add(
        "Desactivar el tiling",
        "Turn tiling off",
        &["quitar mosaico", "disable"],
        Request::Tiling { enabled: false },
    );
    add(
        "Flotar o acoplar la ventana",
        "Float or tile the window",
        &["ventana flotante", "toggle floating"],
        Request::ToggleFloating,
    );
    add(
        "Maximizar o restaurar la ventana",
        "Maximize or restore the window",
        &["agrandar", "toggle maximized"],
        Request::ToggleMaximized,
    );
    add("Cerrar la ventana", "Close the window", &[], Request::Close);

    for (spanish, english, direction) in [
        ("a la izquierda", "left", Direction::Left),
        ("a la derecha", "right", Direction::Right),
        ("arriba", "up", Direction::Up),
        ("abajo", "down", Direction::Down),
    ] {
        add(
            &format!("Enfocar la ventana {}", spanish.replace("a la", "de la")),
            &format!("Focus the window {english}"),
            &["cambiar el foco"],
            Request::Focus { direction },
        );
        add(
            &format!("Mover la ventana {spanish}"),
            &format!("Move the window {english}"),
            &[],
            Request::Move { direction },
        );
    }

    for (spanish, english, keywords, change) in [
        (
            "Ventana más ancha",
            "Wider window",
            &["ensanchar", "resize"][..],
            Resize::Wider,
        ),
        (
            "Ventana más estrecha",
            "Narrower window",
            &["estrechar", "resize"],
            Resize::Narrower,
        ),
        (
            "Ventana más alta",
            "Taller window",
            &["crecer", "resize"],
            Resize::Taller,
        ),
        (
            "Ventana más baja",
            "Shorter window",
            &["encoger", "resize"],
            Resize::Shorter,
        ),
    ] {
        add(spanish, english, keywords, Request::Resize { change });
    }
    add(
        "Restablecer los tamaños",
        "Reset the sizes",
        &["igualar", "resize"],
        Request::ResetSizes,
    );

    add("Pausar Rheo", "Pause Rheo", &["suspender"], Request::Pause);
    add(
        "Reanudar Rheo",
        "Resume Rheo",
        &["continuar"],
        Request::Resume,
    );
    add(
        "Recargar la configuración",
        "Reload the configuration",
        &["releer", "read again"],
        Request::Reload,
    );
    add(
        "Centro de control",
        "Control center",
        &[
            "volumen",
            "brillo",
            "ajustes rápidos",
            "volume",
            "brightness",
            "quick settings",
        ],
        Request::Control,
    );
    add(
        "Ajustes de Rheo",
        "Rheo settings",
        &[
            "configuración",
            "preferencias",
            "temas",
            "preferences",
            "themes",
        ],
        Request::Settings,
    );
    add(
        "Activar los atajos de teclado",
        "Turn keyboard shortcuts on",
        &["keys", "enable"],
        Request::Keyboard { enabled: true },
    );
    add(
        "Desactivar los atajos de teclado",
        "Turn keyboard shortcuts off",
        &["keys", "disable"],
        Request::Keyboard { enabled: false },
    );
    add(
        "Mostrar la barra",
        "Show the bar",
        &["rheo bar", "enable"],
        Request::Bar { enabled: true },
    );
    add(
        "Ocultar la barra",
        "Hide the bar",
        &["cerrar barra", "disable"],
        Request::Bar { enabled: false },
    );
    add(
        "Mostrar el dock",
        "Show the dock",
        &["aplicaciones abajo", "enable"],
        Request::Dock { enabled: true },
    );
    add(
        "Ocultar el dock",
        "Hide the dock",
        &["cerrar dock", "disable"],
        Request::Dock { enabled: false },
    );
    add(
        "Ir a la barra con el teclado",
        "Focus the bar",
        &["enfocar barra"],
        Request::FocusBar,
    );
    add(
        "Salir de Rheo",
        "Quit Rheo",
        &["cerrar Rheo", "parar", "stop"],
        Request::Stop,
    );
    commands
}

/// What the layouts are called in Spanish, and their other names. A layout
/// that is not here is still found by its own name.
fn layout_keywords(name: &str) -> &'static [&'static str] {
    match name {
        "master-stack" => &["principal y pila"],
        "bsp" => &["partición binaria", "espiral"],
        "columns" => &["columnas", "lado a lado", "side by side"],
        "rows" => &["filas"],
        "grid" => &["cuadrícula", "rejilla"],
        "monocle" => &["una sola ventana", "single window"],
        "floating" => &["flotante", "libre"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entry, search};
    use rheo_layout::Layout;

    fn all() -> Vec<Command> {
        commands(&Layout::ALL.map(Layout::name))
    }

    fn best(typed: &str) -> Request {
        let entries: Vec<_> = all()
            .into_iter()
            .map(|command| {
                let aliases = command.keywords.iter().copied();
                Entry::new(&command.spanish, command.request)
                    .with_aliases(aliases.chain([command.english.as_str()]))
            })
            .collect();
        let found = search(&entries, typed, 1);
        found.first().expect(typed).value.clone()
    }

    /// A new request does not compile until it is placed on one side or the
    /// other, so the catalogue cannot be forgotten.
    fn how_many(request: &Request) -> usize {
        match request {
            Request::Status
            | Request::Windows
            | Request::Monitors
            | Request::Layouts
            | Request::Workspaces
            | Request::Keys
            // Found from the launcher, it would only close it.
            | Request::Launcher
            // Nobody knows the number of a window.
            | Request::Window { .. }
            // There are too many, and they are in the window of the settings.
            | Request::Configure { .. }
            // Says where, not what.
            | Request::OnMonitor { .. } => 0,
            Request::Pause
            | Request::Resume
            | Request::Reload
            | Request::NextLayout
            | Request::ResetSizes
            | Request::ToggleFloating
            | Request::ToggleMaximized
            | Request::Close
            | Request::FocusBar
            | Request::Control
            | Request::Settings
            | Request::Stop => 1,
            Request::Tiling { .. }
            | Request::Keyboard { .. }
            | Request::Bar { .. }
            | Request::Dock { .. }
            | Request::CycleWorkspace { .. } => 2,
            Request::Focus { .. } | Request::Move { .. } | Request::Resize { .. } => 4,
            Request::ShowWorkspace { .. } | Request::MoveToWorkspace { .. } => 9,
            Request::SetLayout { .. } => 2 * Layout::ALL.len(),
        }
    }

    #[test]
    fn every_action_is_there_once() {
        let all = all();
        for command in &all {
            assert!(command.request.is_action(), "{}", command.spanish);
            let same = |other: &&Command| other.request == command.request;
            assert_eq!(all.iter().filter(same).count(), 1, "{}", command.spanish);
            let kind = std::mem::discriminant(&command.request);
            let alike = |other: &&Command| std::mem::discriminant(&other.request) == kind;
            assert_eq!(
                all.iter().filter(alike).count(),
                how_many(&command.request),
                "{}",
                command.spanish
            );
        }
        assert_eq!(
            all.len(),
            12 + 5 * 2 + 3 * 4 + 2 * 9 + 2 * Layout::ALL.len()
        );
    }

    #[test]
    fn titles_are_unique_in_each_language() {
        for title in [
            |c: &Command| c.spanish.clone(),
            |c: &Command| c.english.clone(),
        ] {
            let mut titles: Vec<_> = all().iter().map(title).collect();
            titles.sort();
            let before = titles.len();
            titles.dedup();
            assert_eq!(titles.len(), before);
        }
    }

    #[test]
    fn every_layout_has_names_in_spanish() {
        for layout in Layout::ALL {
            assert!(
                !layout_keywords(layout.name()).is_empty(),
                "{}",
                layout.name()
            );
        }
    }

    #[test]
    fn commands_are_found_in_both_languages() {
        let layout = |name: &str| Request::SetLayout {
            name: name.into(),
            everywhere: false,
        };
        for (typed, expected) in [
            ("workspace 3", Request::ShowWorkspace { number: 3 }),
            ("espacio de trabajo 4", Request::ShowWorkspace { number: 4 }),
            ("mover espacio 4", Request::MoveToWorkspace { number: 4 }),
            (
                "espacio de trabajo siguiente",
                Request::CycleWorkspace { forward: true },
            ),
            ("ir 7", Request::ShowWorkspace { number: 7 }),
            ("enviar 7", Request::MoveToWorkspace { number: 7 }),
            ("send 2", Request::MoveToWorkspace { number: 2 }),
            ("columnas", layout("columns")),
            ("columns", layout("columns")),
            ("cuadricula", layout("grid")),
            ("layout siguiente", Request::NextLayout),
            ("tiling on", Request::Tiling { enabled: true }),
            ("desactivar tiling", Request::Tiling { enabled: false }),
            ("mostrar barra", Request::Bar { enabled: true }),
            ("hide bar", Request::Bar { enabled: false }),
            ("flotar", Request::ToggleFloating),
            ("float", Request::ToggleFloating),
            ("maxim", Request::ToggleMaximized),
            ("cerrar ventana", Request::Close),
            ("pausar", Request::Pause),
            ("pause", Request::Pause),
            ("reanudar", Request::Resume),
            ("recargar", Request::Reload),
            ("configuracion", Request::Settings),
            ("salir", Request::Stop),
            ("quit", Request::Stop),
            (
                "mover izquierda",
                Request::Move {
                    direction: Direction::Left,
                },
            ),
            (
                "focus up",
                Request::Focus {
                    direction: Direction::Up,
                },
            ),
            (
                "mas ancha",
                Request::Resize {
                    change: Resize::Wider,
                },
            ),
        ] {
            assert_eq!(best(typed), expected, "{typed}");
        }
    }
}

//! The installer of Rheo, and its uninstaller once installed.

#![windows_subsystem = "windows"]

use std::process::ExitCode;
use std::time::Duration;

use rheo_ipc::Request;
use rheo_render::Language;
use rheo_setup::package::unpack;
use rheo_setup::{Failure, Places, install, is_installed, uninstall};
use rheo_windows::{
    Question, allow_focus_change, attach_console, call, enable_dpi_awareness, language, os_build,
    pipe_name,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// First Windows 11 build.
const WINDOWS_11: u32 = 22000;

const USAGE: &str = "\
Usage: rheo-setup [--quiet] [--uninstall [--forget]]

Installs Rheo for the current user, or updates it.

  --uninstall   Remove it
  --forget      Remove the settings too
  --quiet       Do not ask or show anything";

#[derive(Default)]
struct Wish {
    quiet: bool,
    uninstall: bool,
    forget: bool,
}

fn main() -> ExitCode {
    let mut wish = Wish::default();
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--quiet" => wish.quiet = true,
            "--uninstall" => wish.uninstall = true,
            "--forget" => wish.forget = true,
            _ => {
                attach_console();
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let _ = enable_dpi_awareness();
    match run(&wish) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            if wish.quiet {
                attach_console();
                eprintln!("rheo-setup: {message}");
            } else {
                let heading = say("It could not be done", "No se ha podido hacer");
                // If not even this can be shown, the exit code says it.
                let _ = tell(heading, &message, true);
            }
            ExitCode::FAILURE
        }
    }
}

fn say(english: &'static str, spanish: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::Spanish => spanish,
    }
}

fn tell(heading: &str, text: &str, warning: bool) -> Result<(), String> {
    let close = [say("Close", "Cerrar")];
    ask(heading, text, &close, None, warning).map(drop)
}

fn ask(
    heading: &str,
    text: &str,
    buttons: &[&str],
    mark: Option<&str>,
    warning: bool,
) -> Result<(Option<usize>, bool), String> {
    let question = Question {
        title: "Rheo",
        heading,
        text,
        buttons,
        mark,
        warning,
    };
    question.ask().map_err(|error| error.to_string())
}

/// What went wrong, for whoever is installing.
fn explain(failure: &Failure) -> String {
    match failure {
        Failure::Busy => say(
            "Rheo is running but it does not respond. End rheo.exe in the Task Manager and try \
             again. Nothing has changed.",
            "Rheo está abierto, pero no responde. Termina rheo.exe en el Administrador de tareas \
             y vuelve a intentarlo. No ha cambiado nada.",
        )
        .into(),
        Failure::Broken(reason) => format!(
            "{}\n\n{reason}",
            say(
                "The new version does not start on this computer, so everything is as it was.",
                "La versión nueva no arranca en este equipo, así que todo queda como estaba.",
            )
        ),
        Failure::Halfway(reason) => format!(
            "{}\n\n{reason}",
            say(
                "The update failed and Rheo may not start. Restart Windows and run this installer \
                 again. Your settings are safe.",
                "La actualización ha fallado y puede que Rheo no arranque. Reinicia Windows y \
                 vuelve a abrir este instalador. Tus ajustes están a salvo.",
            )
        ),
        Failure::Other(reason) => reason.clone(),
    }
}

fn run(wish: &Wish) -> Result<(), String> {
    let places = Places::find()?;
    let own = std::env::current_exe().map_err(|error| error.to_string())?;
    let installed_copy = own.parent().is_some_and(|folder| folder == places.folder);
    if wish.uninstall || installed_copy {
        return remove(&places, wish);
    }
    if wish.forget {
        return Err(USAGE.into());
    }
    if os_build() < WINDOWS_11 {
        return Err(say("Rheo needs Windows 11.", "Rheo necesita Windows 11.").into());
    }
    let whole = std::fs::read(&own).map_err(|error| error.to_string())?;
    let package = unpack(&whole).ok_or_else(|| {
        say(
            "This installer is not complete. Get it again.",
            "Este instalador no está completo. Consíguelo de nuevo.",
        )
    })?;
    if !wish.quiet && !wants_to_install(&places)? {
        return Ok(());
    }
    let done = install(&places, &package, VERSION, !wish.quiet).map_err(|f| explain(&f))?;
    if let Some(problem) = done.problem {
        return Err(problem);
    }
    if wish.quiet {
        return Ok(());
    }
    let heading = if done.updated {
        say("Rheo is up to date", "Rheo está actualizado")
    } else {
        say("Rheo is installed", "Rheo está instalado")
    };
    let text = say(
        "It is already running. You will find it as «Rheo» in the Start menu, which opens its \
         settings: turn on there what you want to use.",
        "Ya está en marcha. Lo tienes como «Rheo» en el menú Inicio, que abre sus ajustes: \
         enciende ahí lo que quieras usar.",
    );
    let buttons = [
        say("Open the settings", "Abrir los ajustes"),
        say("Close", "Cerrar"),
    ];
    if ask(heading, text, &buttons, None, false)?.0 == Some(0) {
        allow_focus_change();
        let line = rheo_ipc::encode(&Request::Settings)?;
        let pipe = pipe_name(places.paths.isolated_home.as_deref());
        call(&pipe, &line, Duration::from_secs(5)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn wants_to_install(places: &Places) -> Result<bool, String> {
    let version = format!("{} {VERSION}", say("Version", "Versión"));
    let (heading, text, yes) = if is_installed(places) {
        let details = say(
            "Your settings stay. If Rheo is open, it will close for a moment.",
            "Tus ajustes se conservan. Si Rheo está abierto, se cerrará un momento.",
        );
        (
            say("Update Rheo?", "¿Actualizar Rheo?"),
            format!("{version}\n\n{details}"),
            say("Update", "Actualizar"),
        )
    } else {
        let details = say(
            "Only for you, without administrator permission. It does not open by itself with \
             Windows unless you ask for it in its settings.\n\nIt goes to:",
            "Solo para ti, sin permisos de administrador. No se abre solo con Windows, salvo que \
             lo pidas en sus ajustes.\n\nSe guarda en:",
        );
        (
            say("Install Rheo?", "¿Instalar Rheo?"),
            format!("{version}\n\n{details}\n{}", places.folder.display()),
            say("Install", "Instalar"),
        )
    };
    let buttons = [yes, say("Cancel", "Cancelar")];
    Ok(ask(heading, &text, &buttons, None, false)?.0 == Some(0))
}

fn remove(places: &Places, wish: &Wish) -> Result<(), String> {
    let mut forget = wish.forget;
    if !wish.quiet {
        let heading = say("Uninstall Rheo?", "¿Desinstalar Rheo?");
        let text = say(
            "Your windows return to their place and Rheo goes away.",
            "Tus ventanas vuelven a su sitio y Rheo desaparece.",
        );
        let buttons = [say("Uninstall", "Desinstalar"), say("Cancel", "Cancelar")];
        let mark = say("Delete my settings too", "Borrar también mis ajustes");
        let (answer, marked) = ask(heading, text, &buttons, Some(mark), false)?;
        if answer != Some(0) {
            return Ok(());
        }
        forget |= marked;
    }
    uninstall(places, forget).map_err(|failure| explain(&failure))?;
    if wish.quiet {
        return Ok(());
    }
    tell(
        say("Rheo is no longer installed", "Rheo ya no está instalado"),
        say("There is nothing else to do.", "No hay que hacer nada más."),
        false,
    )
}

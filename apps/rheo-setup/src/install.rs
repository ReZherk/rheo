use std::fs;
use std::io::{self, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rheo_ipc::{Request, Response, decode, encode};
use rheo_recovery::WindowJournal;
use rheo_windows::{
    Autostart, Shortcut, call, pipe_name, remove_registry_key, restore, set_registry_number,
    set_registry_text, show,
};

use crate::Places;
use crate::package::{FILES, Package};

/// This program, once installed, to uninstall.
const SETUP: &str = "rheo-setup.exe";
const ENGINE: &str = FILES[0];
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How long an engine may take to start or to stop.
const WAIT: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_secs(5);

/// Why it did not happen. Everything is as it was, unless it says otherwise.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The engine that is running does not respond, so it has to be ended by
    /// hand.
    Busy,
    /// The new version does not start.
    Broken(String),
    /// It failed and not even the previous version could return.
    Halfway(String),
    /// Anything else.
    Other(String),
}

/// How it went.
#[derive(Debug, PartialEq, Eq)]
pub struct Installed {
    /// There was another version, or the same one.
    pub updated: bool,
    /// Rheo is running.
    pub running: bool,
    /// Something secondary that could not be done.
    pub problem: Option<String>,
}

/// Whether Rheo is already installed.
pub fn is_installed(places: &Places) -> bool {
    places.folder.join(ENGINE).exists()
}

/// Installs Rheo, or updates it. If the new version does not work, the old one
/// returns. With `start`, Rheo is left running even if it was not.
pub fn install(
    places: &Places,
    package: &Package<'_>,
    version: &str,
    start: bool,
) -> Result<Installed, Failure> {
    let folder = &places.folder;
    let mut files = package.files.clone();
    files.push((SETUP, package.program));
    if !files.iter().any(|(name, _)| *name == ENGINE) {
        return Err(Failure::Other("the installer has no engine".into()));
    }
    let updated = is_installed(places);
    fs::create_dir_all(folder).map_err(|error| cannot("create", folder, &error))?;
    // Until it stops, Rheo goes on working.
    let was_running = match prepare(folder, &files, version).and_then(|()| stop(places)) {
        Ok(was_running) => was_running,
        Err(failure) => {
            discard(folder, &files, updated);
            return Err(failure);
        }
    };
    let engine = folder.join(ENGINE);
    let go_back = |done: &[&str]| {
        let mut whole = true;
        for name in done {
            let (now, old) = (folder.join(name), folder.join(format!("{name}.old")));
            // A file that could not be put aside is still the old one.
            if old.exists() || !updated {
                let _ = patiently(|| remove(&now));
            }
            if old.exists() {
                whole &= patiently(|| fs::rename(&old, &now)).is_ok();
            }
        }
        discard(folder, &files, updated);
        if was_running && updated {
            whole &= run(places, &engine).is_ok();
        }
        whole
    };
    let mut done = Vec::new();
    for (name, _) in &files {
        // Also when it fails halfway.
        done.push(*name);
        if let Err(error) = replace(folder, name) {
            let whole = go_back(&done);
            return Err(match cannot("replace", &folder.join(name), &error) {
                Failure::Other(reason) if !whole => Failure::Halfway(reason),
                failure => failure,
            });
        }
    }
    let running = was_running || start;
    if running && let Err(reason) = start_new(places, &engine, version) {
        return Err(if go_back(&done) {
            Failure::Broken(reason)
        } else {
            Failure::Halfway(reason)
        });
    }
    for (name, _) in &files {
        // Whoever was using it may still be ending. The next time will try again.
        let _ = patiently(|| remove(&folder.join(format!("{name}.old"))));
    }
    let size = files.iter().map(|(_, contents)| contents.len()).sum();
    let problem = announce(places, version, size).err();
    Ok(Installed {
        updated,
        running,
        problem: problem.map(|error| format!("Windows does not list Rheo: {error}")),
    })
}

fn cannot(what: &str, path: &Path, error: &io::Error) -> Failure {
    Failure::Other(format!("cannot {what} {}: {error}", path.display()))
}

/// Leaves every file next to the one that it will replace, and checks that the
/// new engine is able to start in this computer.
fn prepare(folder: &Path, files: &[(&str, &[u8])], version: &str) -> Result<(), Failure> {
    for (name, contents) in files {
        // What an interrupted update may have left. The good one is in use.
        if folder.join(name).exists() {
            let _ = remove(&folder.join(format!("{name}.old")));
        }
        let path = folder.join(format!("{name}.new"));
        let written = fs::File::create(&path).and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        });
        written.map_err(|error| cannot("write", &path, &error))?;
    }
    let output = Command::new(folder.join(format!("{ENGINE}.new")))
        .arg("--version")
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| Failure::Broken(error.to_string()))?;
    let said = String::from_utf8_lossy(&output.stdout);
    if output.status.success() && said.trim() == format!("rheo {version}") {
        Ok(())
    } else {
        Err(Failure::Broken(format!("it says {:?}", said.trim())))
    }
}

/// Removes what was prepared, and the folder if it is new.
fn discard(folder: &Path, files: &[(&str, &[u8])], keep_folder: bool) {
    for (name, _) in files {
        let _ = patiently(|| remove(&folder.join(format!("{name}.new"))));
    }
    if !keep_folder {
        let _ = fs::remove_dir(folder);
    }
}

/// A program in use can be renamed, though not removed.
fn replace(folder: &Path, name: &str) -> io::Result<()> {
    let path = folder.join(name);
    if path.exists() {
        patiently(|| fs::rename(&path, folder.join(format!("{name}.old"))))?;
    }
    patiently(|| fs::rename(folder.join(format!("{name}.new")), &path))
}

/// It is fine if it does not exist.
fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Tries again for a moment: a program that ends, or an antivirus, may still
/// have the file.
fn patiently(mut work: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match work() {
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
            outcome => return outcome,
        }
    }
}

fn ask(places: &Places, request: &Request) -> io::Result<Response> {
    let pipe = pipe_name(places.paths.isolated_home.as_deref());
    let line = encode(request).map_err(io::Error::other)?;
    let answer = call(&pipe, &line, ANSWER)?;
    decode(&answer).map_err(io::Error::other)
}

/// Ends the engine, which returns every window to its place. Returns whether
/// it was running, wherever it was installed.
fn stop(places: &Places) -> Result<bool, Failure> {
    match ask(places, &Request::Stop) {
        Ok(Response::Done) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        _ => return Err(Failure::Busy),
    }
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        match ask(places, &Request::Status) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(true),
            _ => thread::sleep(Duration::from_millis(20)),
        }
    }
    Err(Failure::Busy)
}

fn run(places: &Places, engine: &Path) -> Result<Child, String> {
    let mut command = Command::new(engine);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    // Programs opened by Rheo inherit it, and would keep any other one busy.
    if let Some(folder) = std::env::var_os("USERPROFILE").map(PathBuf::from)
        && folder.is_dir()
    {
        command.current_dir(folder);
    }
    if let Some(home) = &places.paths.isolated_home {
        command.env("RHEO_HOME", home);
    }
    command.spawn().map_err(|error| error.to_string())
}

/// Runs the new engine and checks it. If it does not work, it does not go on
/// running: its file could not be replaced.
fn start_new(places: &Places, program: &Path, version: &str) -> Result<(), String> {
    let mut engine = run(places, program)?;
    let outcome = wait_for(places, &mut engine, version);
    if outcome.is_err() {
        if stop(places).is_ok() {
            // It may be ending.
            let deadline = Instant::now() + Duration::from_secs(2);
            while matches!(engine.try_wait(), Ok(None)) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
        }
        // What it hid or moved is in its journal, for the previous version.
        let _ = engine.kill();
        let _ = engine.wait();
    }
    outcome
}

/// Waits until this version answers.
fn wait_for(places: &Places, engine: &mut Child, version: &str) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    loop {
        let reason = match ask(places, &Request::Status) {
            Ok(Response::Status(status)) if status.version == version => return Ok(()),
            Ok(_) => "another version answers".into(),
            Err(error) => error.to_string(),
        };
        if let Ok(Some(status)) = engine.try_wait() {
            return Err(format!("it ended at once ({status})"));
        }
        if Instant::now() >= deadline {
            return Err(reason);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// The entry of the Start menu and the one of the installed applications.
fn announce(places: &Places, version: &str, size: usize) -> io::Result<()> {
    if let Some(menu) = places.shortcut.parent() {
        fs::create_dir_all(menu)?;
    }
    let icon = places.folder.join("rheo.ico");
    Shortcut {
        program: &places.folder.join(ENGINE),
        arguments: "--open",
        icon: &icon,
        description: "Rheo",
    }
    .save(&places.shortcut)?;
    let setup = places.folder.join(SETUP).display().to_string();
    for (name, text) in [
        ("DisplayName", "Rheo"),
        ("DisplayVersion", version),
        ("Publisher", "Rheo"),
        ("DisplayIcon", &icon.display().to_string()),
        ("InstallLocation", &places.folder.display().to_string()),
        ("UninstallString", &format!("\"{setup}\" --uninstall")),
        (
            "QuietUninstallString",
            &format!("\"{setup}\" --uninstall --quiet"),
        ),
    ] {
        set_registry_text(&places.registry, name, text)?;
    }
    for (name, number) in [
        ("NoModify", 1),
        ("NoRepair", 1),
        ("EstimatedSize", (size / 1024) as u32),
    ] {
        set_registry_number(&places.registry, name, number)?;
    }
    Ok(())
}

/// Removes Rheo and, if asked, what the user changed in it. Windows return to
/// their place first.
pub fn uninstall(places: &Places, forget: bool) -> Result<(), Failure> {
    stop(places)?;
    // A previous engine may have died with windows out of sight.
    let (mut journal, opened) = WindowJournal::open(&places.paths.windows);
    if opened.is_ok() && !journal.is_empty() {
        // What cannot be returned now never will be.
        let _ = journal.undo(show, restore);
    }
    let folder = &places.folder;
    let failed = |error: io::Error| Failure::Other(format!("Rheo is only partly removed: {error}"));
    let home = places.paths.isolated_home.as_deref();
    Autostart::new(&folder.join(ENGINE), home)
        .set(false)
        .map_err(failed)?;
    remove(&places.shortcut).map_err(failed)?;
    for name in FILES {
        for suffix in ["", ".old", ".new"] {
            patiently(|| remove(&folder.join(format!("{name}{suffix}")))).map_err(failed)?;
        }
    }
    if forget {
        forget_settings(places).map_err(failed)?;
    }
    // Last, so that whatever fails can be tried again from Windows.
    remove_itself(folder).map_err(failed)?;
    remove_registry_key(&places.registry).map_err(failed)
}

/// Removes what Rheo wrote, and its folders if nobody else put anything there.
fn forget_settings(places: &Places) -> io::Result<()> {
    let paths = &places.paths;
    for file in [
        &paths.config,
        &paths.last_good,
        &paths.journal,
        &paths.windows,
        &paths.windows.with_extension("unreadable.toml"),
        &paths.workspaces,
        &paths.launcher,
    ] {
        remove(file)?;
    }
    if let Some(folder) = paths.config.parent()
        && let Ok(entries) = fs::read_dir(folder)
    {
        // Broken ones that `rheoctl recover` put aside.
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("config.invalid-") && name.ends_with(".toml") {
                remove(&entry.path())?;
            }
        }
    }
    patiently(|| remove(&paths.log))?;
    remove(&paths.log.with_extension("log.1"))?;
    for file in [&paths.log, &paths.config, &paths.journal] {
        if let Some(folder) = file.parent() {
            let _ = fs::remove_dir(folder);
        }
    }
    Ok(())
}

/// Removes this program and its folder. Windows does not let a program remove
/// itself while it runs, so the command interpreter does it right after.
fn remove_itself(folder: &Path) -> io::Result<()> {
    let setup = folder.join(SETUP);
    for suffix in [".old", ".new"] {
        remove(&folder.join(format!("{SETUP}{suffix}")))?;
    }
    let running = std::env::current_exe().and_then(fs::canonicalize);
    let itself = running.is_ok_and(|running| fs::canonicalize(&setup).is_ok_and(|s| s == running));
    if !itself {
        patiently(|| remove(&setup))?;
        // Somebody may have put something there.
        let _ = fs::remove_dir(folder);
        return Ok(());
    }
    // With another name, so that it does not take with it whatever is installed
    // in the meantime.
    let leaving = folder.join(format!("rheo-setup-{}.leaving", std::process::id()));
    let last = match fs::rename(&setup, &leaving) {
        Ok(()) => leaving,
        Err(_) => setup,
    };
    // The names go apart, so that nothing in them is taken for an order. It
    // waits for as long as the last message may be on screen.
    let order = "/d /v:off /c \"for /l %i in (1,1,600) do @(del /f /q \"%RHEO_LAST%\" >nul 2>nul \
         & (if not exist \"%RHEO_LAST%\" (rd \"%RHEO_FOLDER%\" 2>nul & exit)) \
         & ping -n 2 127.0.0.1 >nul)\"";
    Command::new(system_program("cmd.exe"))
        .raw_arg(order)
        .env("RHEO_LAST", &last)
        .env("RHEO_FOLDER", folder)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
}

fn system_program(name: &str) -> PathBuf {
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
    windows.map_or_else(
        || name.into(),
        |windows| windows.join("System32").join(name),
    )
}

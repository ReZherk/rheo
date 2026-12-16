# Desarrollo

## Requisitos

- Windows 11 de 64 bits con sesión interactiva.
- [Rust estable](https://rustup.rs) 1.99 o posterior, con `rustfmt` y `clippy`.
- Visual Studio Build Tools con «Desarrollo para el escritorio con C++» y un SDK de Windows 11.
- Opcional: `cargo install cargo-deny --locked`.

## Tareas habituales

| Tarea | Comando |
|---|---|
| Validación completa, igual que en CI | `powershell -ExecutionPolicy Bypass -File scripts/check.ps1` |
| Pruebas de un crate | `cargo test -p rheo-core` |
| Solo documentación | `powershell -ExecutionPolicy Bypass -File scripts/check-docs.ps1` |
| Crear el instalador en `dist` | `powershell -ExecutionPolicy Bypass -File scripts/package.ps1` |
| Medir rendimiento | `powershell -ExecutionPolicy Bypass -File scripts/measure.ps1` |
| Motor con todos los eventos | Configurar `log.level = "debug"` y `cargo run -p rheo` |

## Trabajar sin tocar tus datos

`RHEO_HOME` aísla por completo una instancia, también su pipe. Puede convivir con tu Rheo habitual:

```powershell
$env:RHEO_HOME = "$env:TEMP\rheo-dev"
cargo run -p rheo            # se para con rheoctl stop, no con Ctrl+C
# en otra terminal, con la misma variable
cargo run -p rheoctl -- windows
```

## Archivos en ejecución

| Archivo | Contenido |
|---|---|
| `%APPDATA%\Rheo\config.toml` | Configuración del usuario, opcional |
| `%LOCALAPPDATA%\Rheo\config.last-good.toml` | Última configuración válida |
| `%LOCALAPPDATA%\Rheo\journal.toml` | Historial de arranques |
| `%LOCALAPPDATA%\Rheo\windows.toml` | Posición original de las ventanas movidas y lista de las ocultas; solo existe mientras las hay |
| `%LOCALAPPDATA%\Rheo\launcher.toml` | Veces y último día que se eligió cada resultado del lanzador |
| `%LOCALAPPDATA%\Rheo\workspaces.toml` | Workspace de cada monitor y ventana, para el siguiente arranque |
| `%LOCALAPPDATA%\Rheo\logs\rheo.log` | Registro; rota a 1 MiB y conserva uno anterior |

## Problemas frecuentes

- **`cargo build` no puede reemplazar `rheo.exe`:** el motor sigue en marcha. `rheoctl stop`.
- **`cannot hide windows safely`:** falta `rheo-watchdog.exe` junto a `rheo.exe`; `cargo build -p rheo` crea los dos.
- **`already running`:** hay otro motor en la sesión con el mismo `RHEO_HOME`.

# Instrucciones para agentes

Fuente única de reglas para cualquier agente (Claude, Codex u otro). El repositorio contiene todo el contexto: no dependas de conversaciones anteriores ni pidas al usuario lo que ya está documentado.

## Antes de tocar código

1. [docs/PROJECT_STATUS.md](docs/PROJECT_STATUS.md): fase actual, siguiente tarea y problemas conocidos.
2. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) y el documento del módulo afectado en [docs/modules/](docs/modules/README.md).
3. Los [ADR](docs/adr/README.md) relacionados. No reabras una decisión aceptada sin datos nuevos.
4. [docs/WINDOWS_COMPATIBILITY.md](docs/WINDOWS_COMPATIBILITY.md) si el cambio toca Win32: recoge límites ya comprobados.

La [visión](docs/VISION.md) y la [especificación](docs/SPECIFICATION.md) dicen qué se quiere construir; el [roadmap](ROADMAP.md), en qué orden.

## Reglas que no se negocian

- `unsafe` solo en `rheo-windows`, siempre con un comentario `// SAFETY:`.
- `rheo-core` y `rheo-layout` no conocen Windows. Las dependencias permitidas están en [dependency-rules.md](docs/architecture/dependency-rules.md).
- Nada que modifique el sistema o ventanas ajenas sin una reversión escrita **antes** de aplicar el cambio ([ADR 0006](docs/adr/0006-reversibilidad.md)).
- Nunca se registran pulsaciones de teclado ni títulos de ventana.
- Sin APIs privadas, inyección en otros procesos, drivers ni permisos de administrador permanentes.
- Sin `unwrap`, `expect` ni `panic` fuera de las pruebas.
- Sin crates vacíos, código ficticio ni opciones de configuración que no hagan nada.
- No inventes métricas ni afirmes que una prueba pasa sin haberla ejecutado.

## Terminado significa

1. Código, pruebas y documentación en el mismo cambio. Documentación obsoleta es un defecto.
2. `powershell -File scripts/check.ps1` en verde.
3. ADR nuevo si hubo una decisión arquitectónica. Los antiguos no se borran: se marcan como reemplazados.
4. `docs/PROJECT_STATUS.md` y `CHANGELOG.md` actualizados, indicando lo que **no** se pudo verificar.

## Pide autorización antes de

Operaciones destructivas, cambios persistentes en el sistema operativo, publicar fuera del equipo (incluido `git push`) y decisiones de licencia.

## Datos prácticos

- Documentación en español; código, comentarios, mensajes de la CLI y registros en inglés ([ADR 0015](docs/adr/0015-politica-de-documentacion.md)).
- Para probar sin tocar los datos reales del usuario, define `RHEO_HOME` con una carpeta temporal: aísla configuración, estado, registro y pipe.
- Solo `apps/rheo/src/mover.rs` mueve u oculta ventanas, y siempre tras anotarlas ([ADR 0016](docs/adr/0016-colocacion-de-ventanas.md), [ADR 0018](docs/adr/0018-workspaces-y-watchdog.md)).
- Nunca actives el tiling sobre el escritorio real del usuario para probar: usa `windows.only_processes` con `test_window.exe`.
- Las pruebas de integración necesitan una sesión interactiva de Windows y muestran ventanas propias un instante, detrás de las demás.

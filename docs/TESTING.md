# Pruebas

| Nivel | Dónde | Qué comprueba |
|---|---|---|
| Unitarias | `src/` de cada crate | Decisiones puras, con una plataforma falsa |
| Contra Windows | `crates/rheo-windows/tests/` | Una ventana real de otro proceso, monitores, pipe |
| Extremo a extremo | `apps/rheo/tests/`, `apps/rheoctl/tests/` | Los ejecutables reales, aislados con `RHEO_HOME`, incluidos cierres forzados |
| Documentación | `scripts/check-docs.ps1` | Enlaces, ADR y módulos |
| Dependencias | `cargo-deny` | Vulnerabilidades, licencias, duplicados |

## Normas

- Un fallo corregido llega con la prueba que lo habría detectado.
- Se espera por una condición con plazo, nunca por un tiempo fijo.
- Las pruebas no tocan los datos reales del usuario, no roban el foco y limpian lo que crean.
- El nombre de la prueba describe el comportamiento garantizado.
- Los layouts (fase 2) se probarán por propiedades: sin solapes, sin salirse del área, sin huecos y deterministas.

## Solo a mano

Repetir antes de publicar una versión; anotar el resultado en [PROJECT_STATUS.md](PROJECT_STATUS.md).

- [ ] Conectar, desconectar y cambiar la escala de un monitor: `rheoctl monitors` lo refleja.
- [ ] Suspender y reanudar el equipo.
- [ ] Cerrar sesión con Rheo en marcha: el journal queda con `running = false`.
- [ ] Ctrl+C y cerrar la ventana de la consola: cierre limpio.
- [ ] Ventana elevada en primer plano: Rheo sigue respondiendo.

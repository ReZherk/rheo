# Pruebas

| Nivel | Dónde | Qué comprueba |
|---|---|---|
| Unitarias | `src/` de cada crate | Decisiones puras, con una plataforma falsa |
| Contra Windows | `crates/rheo-windows/tests/` | Una ventana real de otro proceso (`examples/test_window.rs`), monitores, pipe |
| Extremo a extremo | `apps/rheo/tests/`, `apps/rheoctl/tests/`, `apps/rheo-setup/tests/` | Los ejecutables reales, aislados con `RHEO_HOME`, incluidos cierres forzados y aplicaciones colgadas |
| Documentación | `scripts/check-docs.ps1` | Enlaces, ADR y módulos |
| Dependencias | `cargo-deny` | Vulnerabilidades, licencias, duplicados |

## Normas

- Un fallo corregido llega con la prueba que lo habría detectado.
- Se espera por una condición con plazo, nunca por un tiempo fijo.
- Las pruebas no tocan los datos reales del usuario, no roban el foco y limpian lo que crean.
- Las de teclado pulsan F20 y F21, que ningún teclado normal tiene, con `examples/press.rs`. Las que pulsan la tecla Windows van en `#[ignore]`.
- Las pruebas de tiling limitan el motor a `test_window.exe` con `windows.only_processes`.
- Lo que roba el foco, abre ventanas ajenas o pulsa la tecla Windows va en `#[ignore]`: `cargo test -p rheo -- --ignored`.
- Las ventanas de administrador se simulan al revés: un motor con integridad baja choca con la misma barrera ante ventanas normales.
- Los workspaces 1 y 2 están a la vista con dos monitores: para ocultar, usa uno más alto.
- La barra se prueba con `examples/reader.rs`, que la usa como un lector de pantalla. Durante esas pruebas aparece en los monitores y las ventanas maximizadas se reajustan.
- Para no molestar a quien usa el equipo, `scripts/run-apart.ps1` ejecuta las pruebas en un escritorio invisible. Sirve para todas menos las de teclado, las de barra y la del dock que reserva espacio (`--skip windows_make_room`). Las de barra exigen además que no haya otra barra a la vista.
- El nombre de la prueba describe el comportamiento garantizado.
- Los layouts se prueban por propiedades, con miles de combinaciones: sin solapes, sin salirse del área, sin huecos y deterministas.

## Solo a mano

Repetir antes de publicar una versión; anotar el resultado en [PROJECT_STATUS.md](PROJECT_STATUS.md).

- [ ] Conectar, desconectar y cambiar la escala de un monitor: `rheoctl monitors` lo refleja.
- [ ] Suspender y reanudar el equipo.
- [ ] Cerrar sesión con Rheo en marcha: el journal queda con `running = false`.
- [ ] Instalador: instalar, abrir desde el menú Inicio, actualizar con ventanas en otros workspaces, y desinstalar desde «Aplicaciones instaladas» con y sin los ajustes.
- [ ] «Abrir Rheo con Windows»: cerrar sesión y volver a entrar; desactivarlo en el Administrador de tareas.
- [ ] Tiling con aplicaciones reales: navegador, Explorador, terminal, editor, Office y una UWP.
- [ ] Pantalla completa (vídeo y juego reales) con el tiling activo: no se altera.
- [ ] Workspaces con aplicaciones reales: ocultar y volver con navegador, Office, una UWP y una con icono en la bandeja.
- [ ] Desconectar un monitor con ventanas visibles y ocultas: todas siguen accesibles.
- [ ] Terminar `rheo.exe` desde el Administrador de tareas con ventanas ocultas: reaparecen.
- [ ] Monitores con escalas distintas: `move` entre ellos respeta el tamaño.
- [ ] Abrir desde el lanzador una aplicación clásica y una de la Store: quedan delante y con el foco.
- [ ] Desde el lanzador: abrir un archivo, una página de Configuración y `> notepad`; copiar el resultado de `2+2` y pegarlo.
- [ ] Lanzador con Narrador, con tildes y `ñ`, y con un método de entrada.
- [ ] Barra con Narrador: lee cada botón y avisa al mover el foco.
- [ ] Panel de sonido: arrastrar el deslizador, rueda sobre el altavoz, silenciar, y cambiar de auriculares a altavoces con el panel abierto.
- [ ] Centro de control: SUPER+A en cada monitor, con barra y sin ella; volumen de una aplicación; brillo con el deslizador y con las teclas del portátil; tema; ir a un panel y volver.
- [ ] Panel de Bluetooth: apagar y encender; que aparezca un dispositivo al conectarlo.
- [ ] Multimedia con Spotify y con el navegador: título, pausar, anterior y siguiente.
- [ ] Red con Wi-Fi, con cable y sin conexión.
- [ ] La fecha abre las notificaciones de Windows.
- [ ] Barra en contraste alto, en modo claro y con el tamaño de texto al 200 %.
- [ ] Reiniciar Explorer con la barra a la vista: vuelve a reservar su espacio.
- [ ] Atajos con un teclado físico: cada uno de `rheoctl keys`, y escribir `@`, `#` y `€` con AltGr.
- [ ] Mantener SUPER: aparece la guía en el monitor del ratón, se va al soltar o al usar un atajo, e Inicio no se abre; un toque corto sí lo abre. Bloquear con Win+L mientras se ve.
- [ ] Cambiar un atajo en los ajustes con los atajos encendidos, usarlo, y volver al original.
- [ ] Bloquear con Win+L con los atajos activos y volver: ninguna tecla queda pulsada.
- [ ] Atajos con una ventana elevada en primer plano: no responden, pero el teclado sí.
- [ ] Ajustes: cambiar cada control con el ratón y con el teclado, mover la ventana a otro monitor y abrir el archivo.
- [ ] Barra y lanzador en los cuatro temas y con otro color de énfasis.
- [ ] Dock: abrir un programa clásico, uno de la Store y una aplicación web; ir a una ventana de otro workspace; fijar, quitar y cerrar; una ventana de administrador; a pantalla completa no estorba.
- [ ] Abrir el Administrador de tareas: la barra muestra el escudo y su panel lo explica.

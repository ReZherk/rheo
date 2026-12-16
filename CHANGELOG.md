# Changelog

Formato de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [versionado semántico](https://semver.org/lang/es/).

## [Sin publicar]

### Añadido

- **Instalador** para el usuario actual, sin administrador: entrada en el menú Inicio, actualización que vuelve atrás si falla y desinstalación desde Windows, conservando los ajustes si se quiere.
- **Abrir Rheo con Windows**, apagado de forma predeterminada: en los ajustes o con `rheoctl autostart on|off`.
- `rheo --open` abre los ajustes, y arranca Rheo si hace falta.
- **Dock**, apagado de forma predeterminada: los programas abiertos y los que elijas, en el centro de la parte inferior de la pantalla principal. Un clic abre el programa o va a su ventana, esté en el workspace que esté; con el clic derecho se fija, se quita o se cierra. `rheoctl dock on|off`, el lanzador, los ajustes o `[dock]`. No toca la barra de tareas.
- **Asistente de atajos**: al mantener SUPER aparece una guía con los atajos que sirven en ese momento (`keyboard.guide_ms`, 0 para apagarla), y la página «Atajos» de los ajustes los muestra, los cambia, avisa de los que ya están ocupados y los devuelve al original.
- **Centro de control**: SUPER+A, su botón en la barra, `rheoctl control` o el lanzador. Volumen general y de cada aplicación, brillo del portátil, red, Bluetooth, multimedia, tema, tiling, atajos y pausa, sin cerrarse al usarlo.
- **Ventana de ajustes**: `rheoctl settings`, el menú de la barra o «ajustes» en el lanzador. Cambia `config.toml` al momento y respeta los comentarios.
- **Temas**: como Windows, oscuro, claro y negro puro, con color de énfasis a elegir (`[appearance]`).
- `rheoctl config set <clave> <valor>` y `rheoctl config reset <clave>`.
- La barra y `rheoctl status` avisan de las ventanas de administrador que Rheo no puede ordenar ni ocultar.
- **Rheo Bar**, apagada de forma predeterminada: una barra en cada monitor con la aplicación en uso, los workspaces, botones de tiling, atajos y layout, batería, fecha y hora. Se usa con ratón, teclado o lector de pantalla.
- La barra muestra también volumen, red, Bluetooth, lo que suena y, si se pide, el rendimiento. Cada uno abre un panel con sus opciones, y hay paneles para Rheo, la ventana en uso, los layouts y cada workspace. La fecha abre las notificaciones de Windows.
- `[bar] modules` elige qué se ve y en qué orden, y cada workspace puede tener un símbolo (`icon`).
- `rheoctl bar on|off|focus`, el atajo SUPER+Shift+B y la sección `[bar]` de la configuración.
- **Rheo Launch**: SUPER+Espacio o `rheoctl launcher` abren un buscador de aplicaciones instaladas, también las de la Store, y de acciones de Rheo en español e inglés. Tolera acentos, iniciales y erratas, y ofrece primero lo más usado. Se abre en la pantalla donde está el ratón.
- El lanzador también encuentra archivos y carpetas del usuario y páginas de Configuración de Windows, calcula, ejecuta órdenes que empiezan por `>` y muestra los iconos. La sección `[launcher]` permite apagar el historial y la búsqueda de archivos.
- Nueve workspaces, con o sin tiling y en varios monitores: ir, enviar ventanas, nombre, layout, monitor y aplicaciones propias. Se recuerdan entre ejecuciones.
- `rheoctl workspace <1-9>|move|next|previous|list` y los atajos SUPER+1…9 y SUPER+Shift+1…9.
- `rheo-watchdog.exe`: si el motor muere, muestra las ventanas ocultas y las devuelve a su sitio.
- Atajos de teclado configurables con la tecla Windows, apagados de forma predeterminada: foco, mover, cerrar, maximizar, flotar, layouts y abrir programas. Se listan con `rheoctl keys`.
- Ctrl+Alt+Win+P pausa y reanuda Rheo aunque lo demás falle.
- `rheoctl`: `keys`, `keys on|off`, `layout next`, `maximize` y `close`.
- Tiling, apagado de forma predeterminada: layouts `master-stack`, `bsp`, `columns`, `rows`, `grid`, `monocle` y `floating`, en varios monitores y con separación configurable.
- `rheoctl`: `tiling on|off`, `layout list|set`, `focus`, `move`, `resize` y `float`.
- Layout propio para cada monitor, tamaños ajustables por orden o arrastrando bordes, y cambio de sitio arrastrando una ventana.
- Respeto del tamaño mínimo de cada aplicación.
- Posición original de cada ventana guardada antes de moverla, y restaurada al apagar, pausar, parar, volver a arrancar tras una caída o con `rheoctl recover`.
- Sección `[tiling]` y opción `windows.only_processes` en la configuración.
- Motor residente `rheo`: observa ventanas, foco y monitores mediante eventos y clasifica cada ventana.
- CLI `rheoctl`: `status`, `windows`, `monitors`, `pause`, `resume`, `reload`, `stop`, `doctor` y `recover`.
- Configuración TOML versionada, validada, opcional y con copia de la última válida.
- Modo seguro automático tras tres ejecuciones fallidas seguidas, o manual con `rheo --safe-mode`.
- IPC local versionado, restringido al usuario actual.
- Documentación, ADR, validaciones automáticas y CI.

### Cambiado

- Licencia MIT.
- Con un acento que no se distingue del fondo, la guía de atajos, la barra y el dock usan el color del texto.
- En contraste alto, la barra escribe entre paréntesis los workspaces vacíos y dice si Bluetooth está apagado.

- `rheo.exe` funciona en segundo plano, sin ventana de consola: se para con `rheoctl stop`, ya no con Ctrl+C.

### Corregido

- Una actualización que se queda colgada vuelve a la versión anterior; antes podía mezclar las dos.
- Un cliente que se iba mientras Rheo arrancaba dejaba el motor sin control hasta reiniciarlo.
- Encender el tiling justo después de apagarlo podía perder la posición original de una ventana.
- Pausar o parar ya no reabre programas que el usuario cerró a la bandeja.
- Una ventana soltada o sacada del mosaico en otro monitor se queda en él.
- Tras pausar con SUPER+Shift+P, la siguiente «p» que se escribía al reanudar se perdía.
- Un programa ocupado al abrirse se vuelve a consultar por su tamaño mínimo.
- `rheoctl recover` coloca bien las ventanas con escalas distintas del 100 %, y aparta el registro de ventanas que no puede leer en vez de borrarlo.
- Devolver un ajuste a su valor predeterminado conserva los comentarios del archivo.
- «Abrir Rheo con Windows» refleja si se desactivó en el Administrador de tareas.
- Ajustes: pulsar Enter dos veces ya no cambia otra opción, y el aviso de archivo roto no desaparece hasta arreglarlo.
- Dock: un clic ya no minimiza el programa que estaba detrás de los ajustes.
- La barra no vuelve a ponerse sobre una aplicación a pantalla completa, no repite al mantener Enter y no se cierra con Alt+F4; Shift+F10 abre el menú.
- El lanzador ya no vuelve a listar las aplicaciones cada minuto.
- Los lectores de pantalla reciben los avisos de error y de «sin resultados».
- Desinstalar con los ajustes borra solo los archivos de Rheo de la carpeta de registros.

- Con el equipo ocupado, algunos iconos del lanzador no llegaban a aparecer.
- Recargar la configuración tras cambiar, por ejemplo, la separación apagaba el tiling encendido a mano y olvidaba los layouts elegidos.
- Rheo intentaba ocultar las ventanas de administrador en cada cambio de workspace, aunque Windows nunca lo permite.
- En `master-stack` el lado izquierdo tenía siempre una sola ventana: ahora, al arrastrar o mover una al otro lado, se añade a él, y las demás se recolocan mientras la arrastras.
- Las ventanas se tapaban entre sí cuando sus tamaños mínimos no cabían en una columna: ahora se reparten en varias o comparten un hueco.
- Una ventana podía quedar con un tamaño equivocado si Rheo la medía mientras aún se movía.

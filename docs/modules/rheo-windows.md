# rheo-windows

Código: [crates/rheo-windows](../../crates/rheo-windows)

## Propósito

Ser el único punto de contacto con Win32, con una interfaz segura.

## Responsabilidades

Leer, mover, ocultar y restaurar ventanas, esperar a otro proceso, leer monitores, escuchar eventos, transportar el IPC, interceptar atajos, listar y abrir programas, consultar el sistema y dibujar las superficies de Rheo.

## Límites

No toma decisiones ni conoce la configuración. Mueve lo que se le pide; anotar antes es responsabilidad de quien llama.

## Arquitectura interna

`apps` (aplicaciones instaladas), `files` (nombres de los archivos del usuario), `icons` (iconos), `identity` (de qué programa es una ventana), `registry`, `autostart` (abrir con Windows), `shortcut` (accesos directos), `dialog` (preguntas con ventanas de Windows), `computer` (volumen, red, Bluetooth, multimedia y rendimiento, en un hilo propio), con `mixer` (volumen por aplicación) y `brightness` (brillo), `desktop` (implementa `Platform`), `placement` (capturar, colocar, ocultar, mostrar, restaurar, enfocar), `process` (observar otro proceso), `events` (hilo con bucle de mensajes), `keyboard` (hook, tecla neutra y tiempo que se mantiene SUPER), `launch` (abrir programas), `pipe` (E/S solapada con plazos), `signal` (avisar a otro proceso), `ui` (ventanas de la barra, sus paneles, el lanzador, los ajustes y la guía de atajos, dibujo, accesibilidad y preferencias del usuario), `system` (DPI, versión, procesos, privilegios, consola).

## Dependencias

`rheo-core`, `rheo-input`, `rheo-render`, `windows-sys`, y `windows` con `windows-core` para lo que solo existe en COM.

## Interfaz pública

`Desktop`, `capture`, `place`, `restore`, `relocate`, `hide`, `show`, `identify`, `still_exists`, `focus`, `focus_desktop`, `Process`, `close`, `toggle_maximized`, `Keyboard`, `KeyboardEvent`, `KeyboardRelease`, `Glance`, `launch`, `default_browser`, `installed_apps`, `App`, `EventSource`, `SourceEvent`, `Signal`, `Signals`, `run_ui`, `Wanted`, `StripApp`, `Strip`, `PaletteApp`, `PaletteShape`, `FieldColors`, `preferences`, `language`, `clock`, `power`, `app_name`, `PipeServer`, `Stopper`, `call`, `pipe_name` y funciones de sistema.

## Eventos

Emite `SourceEvent`. Catálogo en [event-system.md](../architecture/event-system.md).

## Ciclo de vida

`EventSource`, `Keyboard` y `PipeServer` liberan sus recursos al destruirse. Hay que llamar a `enable_dpi_awareness` antes de usar `Desktop`.

## Concurrencia

`EventSource` y `Keyboard` crean su hilo; `KeyboardRelease` se usa desde cualquiera; `serve` ocupa el de quien lo llama; `Stopper` se usa desde cualquiera. `Desktop` se puede usar en cualquier hilo. `run_ui` ocupa el hilo que lo llama: su procedimiento de ventana solo anota avisos, y un bucle los atiende. `installed_apps` bloquea el de quien lo llama: no debe ser uno con ventanas.

## Errores

`io::Error` con el código de Windows. Una ventana desaparecida es `None`, no un error.

## Restricciones

Límites de Windows en [WINDOWS_COMPATIBILITY.md](../WINDOWS_COMPATIBILITY.md).

## Pruebas

Integración contra Windows real; necesitan una sesión interactiva. `cargo test -p rheo-windows --test apps` solo consulta: no muestra ventanas ni abre nada.

## Rendimiento

Las ventanas ocultas se descartan con la primera llamada. Se abre cada proceso para leer su nombre, sin caché. `place` no espera a la aplicación, salvo hasta 150 ms para que una ventana deje de estar maximizada. Medir los bordes cuesta 1 ms, o hasta 50 si la ventana se está moviendo. Enfocar espera hasta 150 ms a que la ventana sea visible. Preguntar el tamaño mínimo espera como mucho 50 ms. Listar 166 aplicaciones tardó entre 0,56 y 0,91 s en treinta ejecuciones en *release*, casi todo dentro de Windows, y repetirlo en el mismo proceso apenas ahorra: hay que hacerlo antes de que el usuario lo necesite y conservar el resultado.

## Seguridad

Único crate con `unsafe`. Pipe restringido al usuario, con límites de tamaño y tiempo. Permiso mínimo al abrir procesos. El callback del teclado no guarda ni registra lo que ve. La lista de aplicaciones no se guarda ni se registra.

## Estado y limitaciones

`installed_apps` devuelve lo mismo que el menú Inicio, también los enlaces a documentos, webs y juegos que ponen algunos instaladores. No avisa cuando se instala o quita una aplicación. Abrir sus destinos con `launch` está pendiente de comprobar; que Windows los resuelve, comprobado con todos. Maximizar o mover por programa no genera aviso. Las aplicaciones UWP aparecerán como `ApplicationFrameHost.exe`. Los avisos de pantalla, energía y fin de sesión no se han probado con cambios reales, ni la colocación con DPI mixto.

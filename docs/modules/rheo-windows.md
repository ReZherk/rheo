# rheo-windows

Código: [crates/rheo-windows](../../crates/rheo-windows)

## Propósito

Ser el único punto de contacto con Win32, con una interfaz segura.

## Responsabilidades

Leer, mover, ocultar y restaurar ventanas, esperar a otro proceso, leer monitores, escuchar eventos, transportar el IPC, interceptar atajos, abrir programas, consultar el sistema y dibujar las superficies de Rheo.

## Límites

No toma decisiones ni conoce la configuración. Mueve lo que se le pide; anotar antes es responsabilidad de quien llama.

## Arquitectura interna

`desktop` (implementa `Platform`), `placement` (capturar, colocar, ocultar, mostrar, restaurar, enfocar), `process` (observar otro proceso), `events` (hilo con bucle de mensajes), `keyboard` (hook y tecla neutra), `launch` (abrir programas), `pipe` (E/S solapada con plazos), `signal` (avisar a otro proceso), `ui` (ventana de la barra, dibujo, accesibilidad y preferencias del usuario), `system` (DPI, versión, procesos, privilegios, consola).

## Dependencias

`rheo-core`, `rheo-input`, `rheo-render`, `windows-sys`, y `windows` con `windows-core` para lo que solo existe en COM.

## Interfaz pública

`Desktop`, `capture`, `place`, `restore`, `relocate`, `hide`, `show`, `identify`, `still_exists`, `focus`, `focus_desktop`, `Process`, `close`, `toggle_maximized`, `Keyboard`, `KeyboardRelease`, `launch`, `default_browser`, `EventSource`, `SourceEvent`, `Signal`, `run_strips`, `StripApp`, `Strip`, `preferences`, `language`, `clock`, `power`, `app_name`, `PipeServer`, `Stopper`, `call`, `pipe_name` y funciones de sistema.

## Eventos

Emite `SourceEvent`. Catálogo en [event-system.md](../architecture/event-system.md).

## Ciclo de vida

`EventSource`, `Keyboard` y `PipeServer` liberan sus recursos al destruirse. Hay que llamar a `enable_dpi_awareness` antes de usar `Desktop`.

## Concurrencia

`EventSource` y `Keyboard` crean su hilo; `KeyboardRelease` se usa desde cualquiera; `serve` ocupa el de quien lo llama; `Stopper` se usa desde cualquiera. `Desktop` se puede usar en cualquier hilo. `run_strips` ocupa el hilo que lo llama: su procedimiento de ventana solo anota avisos, y un bucle los atiende.

## Errores

`io::Error` con el código de Windows. Una ventana desaparecida es `None`, no un error.

## Restricciones

Límites de Windows en [WINDOWS_COMPATIBILITY.md](../WINDOWS_COMPATIBILITY.md). `on_console_close` solo se puede fijar una vez por proceso.

## Pruebas

Integración contra Windows real; necesitan una sesión interactiva.

## Rendimiento

Las ventanas ocultas se descartan con la primera llamada. Se abre cada proceso para leer su nombre, sin caché. `place` no espera a la aplicación, salvo hasta 150 ms para que una ventana deje de estar maximizada. Medir los bordes cuesta 1 ms, o hasta 50 si la ventana se está moviendo. Enfocar espera hasta 150 ms a que la ventana sea visible. Preguntar el tamaño mínimo espera como mucho 50 ms.

## Seguridad

Único crate con `unsafe`. Pipe restringido al usuario, con límites de tamaño y tiempo. Permiso mínimo al abrir procesos. El callback del teclado no guarda ni registra lo que ve.

## Estado y limitaciones

Maximizar o mover por programa no genera aviso. Las aplicaciones UWP aparecerán como `ApplicationFrameHost.exe`. Los avisos de pantalla, energía y fin de sesión no se han probado con cambios reales, ni la colocación con DPI mixto.

# Especificación del producto

Requisitos acordados con el creador del proyecto. Describe el **destino**, no el estado actual (ver [PROJECT_STATUS.md](PROJECT_STATUS.md)). El orden lo fija el [roadmap](../ROADMAP.md).

## Window Manager (fases 1 y 2)

- Tiling dinámico; detección de ventanas existentes y nuevas; redimensionado automático.
- Foco y navegación direccional; mover e intercambiar ventanas.
- Ventanas flotantes, a pantalla completa y siempre visibles; diálogos y emergentes.
- Reglas y exclusiones por aplicación; gaps y bordes configurables; animaciones opcionales.
- Multimonitor con distintas resoluciones y DPI, y conexión y desconexión en caliente.
- Layouts: Master Stack, BSP, Columns, Rows, Grid, Monocle, Floating, Scrolling (Niri) y personalizados.
- El motor funciona sin interfaz gráfica.
- **Smart Layouts:** por workspace, según el número de ventanas, respetando tamaños mínimos, con distribuciones guardadas y selector visual.

## Keyboard Engine (fase 3)

Sin AutoHotkey ni drivers. La tecla Windows actúa como SUPER. Todos los atajos son personalizables:

| Atajo | Acción | Atajo | Acción |
|---|---|---|---|
| SUPER+Enter | Terminal | SUPER+1–9 | Ir a workspace |
| SUPER+Q | Cerrar ventana | SUPER+Shift+1–9 | Mover a workspace |
| SUPER+E | Explorador | SUPER+F | Pantalla completa |
| SUPER+B | Navegador | SUPER+V | Alternar flotante |
| SUPER+Space | Command Palette | SUPER+T | Cambiar layout |
| SUPER+Flechas | Cambiar foco | SUPER+Shift+R | Recargar configuración |
| SUPER+Shift+Flechas | Mover ventana | SUPER+Shift+P | Pausar Rheo |
| Alt+Tab | Selector de Rheo, si es compatible | | |

- Intercepta solo lo necesario; restaura los atajos originales al pausar, cerrar o desinstalar.
- No almacena pulsaciones ni cambia el registro de forma permanente.
- Respeta combinaciones protegidas y accesibilidad. Un fallo nunca inutiliza el teclado.
- **Shortcut Assistant (fase 7):** al mantener SUPER, guía contextual de atajos con retardo configurable.

## Workspaces (fase 4)

Nombre, icono, identificador, layout, monitor, fondo, aplicaciones asignadas, reglas y perfil. Ejemplos: Development, Web, Design, Communication, Media, Gaming. Cambio por teclado y ratón, mover ventanas y previsualización. Sin depender de APIs privadas.

## Rheo Bar (fase 5)

- **Izquierda, contextual:** logotipo, menú, aplicación activa, acciones de ventana y automatizaciones. Integración progresiva de menús de aplicaciones con Win32 y UI Automation, con alternativa cuando no sea posible.
- **Centro:** workspaces interactivos con indicadores y previsualización, selector de layouts.
- **Derecha, sistema:** audio, red, Bluetooth, batería, rendimiento, fecha, notificaciones, multimedia y acceso al centro de control.
- Detalles en paneles desplegables; modular, configurable y accesible.

## Rheo Launch (fase 6)

Buscar aplicaciones, archivos y ajustes; ejecutar comandos; cambiar layout, workspace, perfil y tema; mover ventanas; calcular; restaurar sesiones; extensiones futuras. Rápido y completamente navegable por teclado.

## Desktop Experience (fase 7)

- **Rheo Control:** volumen general y por aplicación, dispositivos de audio, red, Bluetooth, batería, energía, brillo cuando sea compatible, rendimiento, multimedia, notificaciones, pantallas, no molestar y pausa de Rheo. Comunica las limitaciones de cada función.
- **Sesiones** (aplazado)**:** aplicaciones, posiciones, tamaños, workspaces, layouts, monitores, directorios y documentos cuando la aplicación lo permita. Tolerante a errores; no promete restaurar el contenido de aplicaciones de terceros.
- **Perfiles** (aplazado)**:** Normal, Development, Focus, Gaming, Presentation y Minimal. Cambian módulos, layouts, notificaciones y atajos. Gaming suspende el tiling y libera atajos conflictivos.
- **Temas:** colores, tipografías, bordes, separaciones, transparencia, desenfoque, animaciones, iconos, fondos y esquinas. Incluye Dark, Light y AMOLED. Hechos los colores y los temas; lo demás, aplazado.
- **Ajustes gráficos:** comparten con el TOML una única fuente de verdad; validación, versionado, migraciones y recuperación.

## CLI `rheoctl`

`status`, `reload`, `pause`, `resume`, `workspace next|list`, `layout list|set <nombre>`, `session save|restore`, `doctor`, `recover`, sobre un IPC local versionado y seguro.

## Recovery Engine

Recuperación ante fallos, bloqueos, configuraciones inválidas, monitores, inicialización, shell y actualizaciones fallidas. Incluye Safe Mode, salida de emergencia, watchdog cuando sea necesario, restauración de barra de tareas, atajos, ventanas y shell, copias de configuración, registro estructurado y desinstalación limpia. Operaciones idempotentes y probadas.

## Restricciones

Sin Electron en lo residente; sin depender de AutoHotkey, GlazeWM, Zebar o Komorebi; sin drivers de kernel; sin APIs privadas como requisito; sin inyección como estrategia habitual; sin administrador permanente; sin procesos residentes redundantes. Windows 11 de 64 bits.

Diseño visual en [design/design-system.md](design/design-system.md); objetivos de rendimiento en [PERFORMANCE.md](PERFORMANCE.md).

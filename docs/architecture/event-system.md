# Sistema de eventos

## Principio

Un evento de Windows llega tarde, puede repetirse, y el `HWND` puede estar ya reciclado. Por eso `PlatformEvent` solo dice *qué mirar*, y el motor consulta el estado real con `Platform`. Procesar dos veces un evento, o en otro orden, da el mismo resultado. Decisión en [ADR 0003](../adr/0003-arquitectura-orientada-a-eventos.md).

## Catálogo

| Evento de Rheo | Origen en Windows | Reacción del motor |
|---|---|---|
| `WindowChanged(id)` | `EVENT_OBJECT_SHOW/HIDE/DESTROY`, `CLOAKED/UNCLOAKED`, `EVENT_SYSTEM_MINIMIZESTART/END` | Reinspecciona la ventana, la olvida si ya no es visible y recoloca lo necesario |
| `WindowGrabbed(id)` | `EVENT_SYSTEM_MOVESIZESTART` | Recuerda cuál es y dónde estaba; no la mueve hasta que se suelte |
| `WindowDragging(id)` | `EVENT_OBJECT_LOCATIONCHANGE` de esa ventana, como mucho cada 30 ms | Las demás le hacen sitio donde apunta el ratón ([ADR 0019](../adr/0019-arrastre-en-vivo.md)) |
| `WindowDragged(id)` | `EVENT_SYSTEM_MOVESIZEEND` | Si cambió de tamaño, reparte de nuevo; si se movió, ocupa el hueco al que apunta, también en otro monitor; si no, vuelve al suyo |
| `ForegroundChanged` | `EVENT_SYSTEM_FOREGROUND` | Consulta el foco y reinspecciona esa ventana |
| `DesktopChanged` | `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE` (área de trabajo), reanudación de energía | Reconstruye todo |
| `Emergency` | `WM_HOTKEY` (Ctrl+Alt+Win+P) | Suelta el teclado y pausa; si ya estaba en pausa, reanuda |
| `SessionEnding` | `WM_ENDSESSION` | Cierre limpio |
| `Stopped` | Fin del hilo de eventos | Salida con error |

Los eventos de ventanas hijas y de elementos internos (cursor, barras de desplazamiento) se filtran en el callback o al inspeccionar.

## Deliberadamente fuera

- `EVENT_OBJECT_LOCATIONCHANGE`, salvo en la ventana que se está arrastrando: se dispara sin parar, también al mover el cursor. Consecuencia: maximizar o mover una ventana por programa no avisa. `rheoctl windows` reconstruye antes de responder. Con el tiling activo tampoco hace falta: antes de cada plan se reinspeccionan las ventanas en mosaico, y maximizar se respeta a propósito. La contrapartida es que salir de pantalla completa no recoloca hasta el siguiente aviso.
- `EVENT_OBJECT_NAMECHANGE`: los títulos no se leen.

## Añadir un evento

1. Comprobar su frecuencia real con `log.level = "debug"`.
2. Añadir el rango más estrecho posible en `rheo-windows/src/events.rs`.
3. Reutilizar un `PlatformEvent` si la reacción es la misma.
4. Actualizar esta tabla y probar la reacción con el `Platform` falso de `rheo-core`.

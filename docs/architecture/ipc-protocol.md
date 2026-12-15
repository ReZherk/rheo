# Protocolo IPC, versión 1

Tipos en `rheo-ipc`; transporte en `rheo-windows`. Decisión en [ADR 0011](../adr/0011-comunicacion-ipc.md).

## Transporte

- Pipe `\\.\pipe\rheo-<sesión>`; con `RHEO_HOME` se añade un hash de esa ruta.
- Una petición y una respuesta por conexión. Cada mensaje es **una línea de JSON en UTF-8** terminada en `\n`.
- Límites: petición 64 KiB, respuesta 1 MiB, 2 s por cliente en cada sentido.
- Acceso solo para el usuario actual y SYSTEM. Clientes remotos rechazados. El cliente se conecta con nivel *identification*, de modo que el servidor no puede suplantarlo.
- La existencia del pipe es también el cerrojo de instancia única.

## Mensajes

```json
{"version":1,"body":{"type":"status"}}
{"version":1,"body":{"type":"done"}}
{"version":1,"body":{"type":"error","message":"…"}}
```

| Petición | Respuesta | Efecto |
|---|---|---|
| `status` | `status` | — |
| `windows` | `windows` | Reconstruye la foto del escritorio |
| `monitors` | `monitors` | — |
| `pause` / `resume` | `done` | Cambia el modo |
| `reload` | `done` o `error` | Relee la configuración; si falla, no cambia nada |
| `tiling` + `enabled` | `done` o `error` | Organiza las ventanas, o las devuelve |
| `layouts` | `layouts` | — |
| `set-layout` + `name`, `everywhere` | `done` o `error` | Cambia el layout del workspace en uso, o de todos |
| `resize` + `change` | `done` o `error` | `wider`, `narrower`, `taller`, `shorter`, sobre la ventana enfocada |
| `reset-sizes` | `done` | Reparto inicial en el workspace en uso |
| `focus` / `move` + `direction` | `done` o `error` | `left`, `right`, `up`, `down` |
| `toggle-floating` | `done` o `error` | Saca la ventana enfocada del mosaico, o la devuelve |
| `next-layout` | `done` | Siguiente layout en el workspace en uso |
| `toggle-maximized` | `done` o `error` | Maximiza la ventana enfocada, o la devuelve a su hueco |
| `close` | `done` o `error` | Pide a la ventana enfocada que se cierre |
| `workspaces` | `workspaces` | — |
| `show-workspace` + `number` | `done` o `error` | Va a un workspace, del 1 al 9 |
| `cycle-workspace` + `forward` | `done` o `error` | Siguiente o anterior con ventanas fuera de la vista |
| `move-to-workspace` + `number` | `done` o `error` | Envía la ventana enfocada |
| `keyboard` + `enabled` | `done` o `error` | Activa o apaga los atajos |
| `keys` | `keys` | — |
| `bar` + `enabled` | `done` o `error` | Muestra o quita la barra |
| `launcher` | `done` o `error` | Abre el lanzador, o lo cierra |
| `focus-bar` | `done` o `error` | Lleva el teclado a la barra del monitor en uso |
| `on-monitor` + `monitor`, `request` | La de `request` | Hace la petición como si el usuario estuviera en ese monitor |
| `stop` | `done` | Muestra y restaura las ventanas, y cierra tras responder |

## Compatibilidad

La versión se comprueba **antes** que el contenido. Añadir una petición o un campo opcional no cambia la versión; quitar, renombrar o cambiar el significado, sí. No hay negociación: motor y CLI se distribuyen juntos.

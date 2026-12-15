# Visión general

```text
            rheoctl ──── pipe con nombre (JSON, v1) ────┐
                                                        ▼
┌───────────────────────── rheo.exe ──────────────────────────────┐
│                                                                 │
│  rheo-events ── SourceEvent ──►┌──────────────┐◄── Request ── rheo-control
│  (bucle de mensajes Win32)     │ hilo principal│─── Response ─► (servidor del pipe)
│                                │  Service      │                │
│                                │  └ Engine ────┼─ Platform ─► Win32 / DWM
│                                └──────────────┘                │
└─────────────────────────────────────────────────────────────────┘
        │                                   │
   %APPDATA%\Rheo                    %LOCALAPPDATA%\Rheo
   config.toml                       journal.toml, config.last-good.toml, logs\
```

Hoy hay **un proceso residente**. La barra, el lanzador y el centro de control podrán ser módulos de ese proceso u otro proceso; se decidirá con medidas en la fase 5 ([ADR 0012](../adr/0012-renderizado-nativo.md)).

## Arranque

1. Crear el pipe. Si ya existe, hay otro motor: salir sin tocar nada.
2. Anotar la ejecución en el journal, que la da por fallida hasta que demuestre lo contrario.
3. Cargar la configuración (archivo → última válida → valores predeterminados), o los predeterminados en modo seguro.
4. Activar el registro y el reconocimiento de DPI por monitor.
5. Suscribirse a los eventos y **después** enumerar, para no perder cambios intermedios.
6. Atender el pipe.

## Cierre

Por `rheoctl stop`, Ctrl+C, cierre de consola o fin de sesión: se anota el cierre limpio, se liberan los hooks, se atiende al cliente en curso y se termina. Si el hilo de eventos muere, el motor sale con error en lugar de seguir a ciegas.

## Estado previsto

La fase 2 añadirá un crate `rheo-layout` (geometría pura) y un **ejecutor** que aplique posiciones, con el journal de ventanas delante. Los demás crates propuestos (`rheo-input`, `rheo-workspace`, `rheo-render`, `rheo-bar`, `rheo-launcher`, `rheo-control`, `rheo-sessions`, `rheo-theme`) se crearán cuando empiece su fase ([ADR 0005](../adr/0005-arquitectura-modular.md)).

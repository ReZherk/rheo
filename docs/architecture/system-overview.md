# Visión general

```text
            rheoctl ──── pipe con nombre (JSON, v1) ────┐
                                                        ▼
┌───────────────────────── rheo.exe ──────────────────────────────┐
│                                                                 │
│  rheo-events ── SourceEvent ──►┌──────────────┐◄── Request ── rheo-control
│  (bucle de mensajes Win32)     │ hilo principal│─── Response ─► (servidor del pipe)
│                                │  Service      │                │
│                                │  ├ Engine ────┼─ Platform ─► Win32 / DWM
│                                │  └ Mover ─────┼─ place, hide ► otras apps
│                                └──────────────┘                │
└─────────────────────────────────────────────────────────────────┘
        │                                   │
   %APPDATA%\Rheo                    %LOCALAPPDATA%\Rheo
   config.toml                       journal.toml, windows.toml,
                                     workspaces.toml,
                                     config.last-good.toml, logs\
```

Hay **un proceso residente**, y un segundo, `rheo-watchdog.exe`, desde que se oculta la primera ventana: duerme hasta que el motor termina y entonces muestra lo que estuviera oculto ([ADR 0018](../adr/0018-workspaces-y-watchdog.md)). La barra y el lanzador son un tercer proceso, `rheo-ui.exe`, que solo existe si se usa alguno de los dos ([ADR 0012](../adr/0012-renderizado-nativo.md)).

## Arranque

1. Crear el pipe. Si ya existe, hay otro motor: salir sin tocar nada.
2. Anotar la ejecución en el journal, que la da por fallida hasta que demuestre lo contrario.
3. Cargar la configuración (archivo → última válida → valores predeterminados), o los predeterminados en modo seguro.
4. Activar el registro y el reconocimiento de DPI por monitor.
5. Suscribirse a los eventos, mostrar y devolver a su sitio las ventanas que dejó una ejecución fallida y **después** enumerar.
6. Atender el pipe.

## Cierre

Por `rheoctl stop`, Ctrl+C, cierre de consola o fin de sesión: se suelta el teclado, se muestran las ventanas ocultas y se devuelven todas a su sitio, se anota el cierre limpio, se liberan los hooks, se atiende al cliente en curso y se termina. Si el hilo de eventos muere, el motor sale con error en lugar de seguir a ciegas.

## Mover ventanas

```text
aviso o petición ─► Engine cambia ─► plan() ─► anotar originales ─► place() ─► ¿rechazada? ─► replanificar
```

Decisión y garantías en el [ADR 0016](../adr/0016-colocacion-de-ventanas.md).

## Cambiar de workspace

```text
orden ─► Engine cambia ─► vigilante en marcha ─► anotar ocultas ─► colocar ─► mostrar ─► foco ─► ocultar
```

En ese orden las ventanas llegan colocadas y tapan a las que se van. El foco se mueve antes de ocultar porque, si no, Windows elegiría otra ventana.

## Barra

```text
Engine cambia ─► ¿cambió lo que muestra? ─► señal ─► rheo-ui pregunta status y workspaces ─► repinta
botón ─► rheo-ui ─► on-monitor + petición ─► Engine
```

La señal es un evento de Windows con nombre, sin datos: varios cambios seguidos cuentan como uno. `rheo-ui` termina solo si no se quiere ni la barra ni el lanzador, o si el motor desaparece. Si falla, Windows libera su espacio y el motor la reabre, salvo que dure menos de 60 s.

## Lanzador

```text
atajo ─► Engine ─► señal propia ─► rheo-ui abre la ventana y toma el foco ─► escribir ─► rheo-search
Enter ─► devuelve el foco ─► abrir la aplicación, o pedir la acción al Engine
```

Devolver el foco antes de pedir hace que «cerrar la ventana» actúe sobre la que se estaba usando. Con los atajos encendidos, `rheo-ui` espera con la ventana creada y las aplicaciones listadas; si no, arranca la primera vez que se pide. Se abre en el monitor del ratón, y las acciones sobre workspaces y layouts se piden para él con `on-monitor`. Si el motor rechaza la acción, el lanzador se vuelve a abrir con el motivo.

## Atajos

```text
tecla ─► rheo-keyboard ─► ¿está en la tabla? ─ no ─► pasa intacta
                                 └─ sí ─► se oculta ─► hilo principal ─► el mismo comando que rheoctl
```

Detalles en el [ADR 0017](../adr/0017-atajos-sin-estado-y-foco.md).

## Estado previsto

Los demás crates propuestos (`rheo-control`, `rheo-sessions`, `rheo-theme`) se crearán cuando empiece su fase ([ADR 0005](../adr/0005-arquitectura-modular.md)). Los workspaces viven en `rheo-core`: comparten todo su estado con el tiling.

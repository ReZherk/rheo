# Decisiones de arquitectura

Un ADR recoge una decisión difícil de revertir y su porqué. Estados: **Propuesta** (dirección preferida, falta validarla), **Aceptada**, **Reemplazada por NNNN**. Nunca se borran ni se reescriben: una decisión nueva reemplaza a la anterior.

Para crear uno, copia [template.md](template.md) con el siguiente número y añádelo a la tabla.

| ADR | Decisión | Estado |
|---|---|---|
| [0001](0001-uso-de-rust.md) | Rust como lenguaje principal | Aceptada |
| [0002](0002-apis-publicas-de-windows.md) | Solo APIs públicas, con `windows-sys` y `unsafe` aislado | Aceptada |
| [0003](0003-arquitectura-orientada-a-eventos.md) | Eventos como avisos y un único dueño del estado | Aceptada |
| [0004](0004-configuracion-toml.md) | Configuración TOML estricta y versionada | Aceptada |
| [0005](0005-arquitectura-modular.md) | Cargo Workspace que crece por necesidad | Aceptada |
| [0006](0006-reversibilidad.md) | Escribir la reversión antes de actuar | Aceptada |
| [0007](0007-conservar-dwm.md) | Conservar DWM | Aceptada |
| [0008](0008-motor-de-teclado.md) | Hook de bajo nivel en un hilo dedicado | Aceptada |
| [0009](0009-estrategia-de-workspaces.md) | Workspaces propios ocultando ventanas | Aceptada |
| [0010](0010-estrategia-de-recuperacion.md) | Journal que presume el fallo y modo seguro | Aceptada |
| [0011](0011-comunicacion-ipc.md) | Pipe con nombre y JSON por líneas | Aceptada |
| [0012](0012-renderizado-nativo.md) | Direct2D y DirectWrite por software, en un proceso aparte | Aceptada |
| [0013](0013-barra-superior.md) | Barra como AppBar | Aceptada |
| [0014](0014-politica-de-dependencias.md) | Dependencias mínimas y auditadas | Aceptada |
| [0015](0015-politica-de-documentacion.md) | Docs as Code, en español | Aceptada |
| [0016](0016-colocacion-de-ventanas.md) | Planificar, anotar y después mover | Aceptada |
| [0017](0017-atajos-sin-estado-y-foco.md) | Atajos sin estado y derecho al foco | Aceptada |
| [0018](0018-workspaces-y-watchdog.md) | Reglas de los workspaces y proceso vigilante | Aceptada |
| [0019](0019-arrastre-en-vivo.md) | Recolocar mientras se arrastra | Aceptada |
| [0020](0020-estado-del-equipo-y-paneles.md) | Estado del equipo y paneles | Aceptada |
| [0021](0021-ajustes-y-temas.md) | Ajustes y temas | Aceptada |
| [0022](0022-centro-de-control.md) | Centro de control | Aceptada |
| [0023](0023-asistente-de-atajos.md) | Asistente de atajos | Aceptada |
| [0024](0024-dock.md) | Dock propio de aplicaciones | Aceptada |
| [0025](0025-instalador-propio.md) | Instalador propio por usuario | Aceptada |

# Reglas de dependencia

```text
rheo      ─► rheo-bar, rheo-core, rheo-config, rheo-input, rheo-ipc, rheo-recovery, rheo-windows
rheo-watchdog (en apps/rheo) ─► rheo-config, rheo-recovery, rheo-windows
rheo-ui (en apps/rheo) ─► rheo-bar, rheo-config, rheo-core, rheo-dock, rheo-ipc, rheo-launcher, rheo-recovery,
                         rheo-render, rheo-settings, rheo-shortcuts, rheo-windows
rheoctl   ─► rheo-config, rheo-ipc, rheo-recovery, rheo-windows
rheo-setup ─► rheo-config, rheo-ipc, rheo-recovery, rheo-render, rheo-windows

rheo-windows   ─► rheo-core, rheo-input, rheo-render
rheo-bar       ─► rheo-core, rheo-ipc, rheo-render
rheo-dock      ─► rheo-render
rheo-launcher  ─► rheo-ipc, rheo-render, rheo-search
rheo-settings  ─► rheo-config, rheo-input, rheo-ipc, rheo-layout, rheo-render, rheo-shortcuts
rheo-shortcuts ─► rheo-config, rheo-input, rheo-ipc, rheo-layout, rheo-render, rheo-search
rheo-render    ─► (nada)
rheo-recovery  ─► rheo-config, rheo-core
rheo-core      ─► rheo-layout
rheo-config    ─► rheo-input, rheo-ipc, rheo-layout
rheo-layout    ─► (nada)
rheo-input     ─► (nada)
rheo-search    ─► rheo-ipc
rheo-ipc       ─► (nada interno)
```

1. `rheo-layout` y `rheo-input` no dependen de nada; `rheo-core`, solo de `rheo-layout`. Ninguno usa bibliotecas externas.
2. Solo `rheo-windows` depende de `windows-sys`, `windows` y `windows-core`, y contiene `unsafe`. `windows` se usa solo para interfaces COM y WinRT.
3. `rheo-windows` no conoce configuración, protocolo ni políticas.
4. `rheo-ipc` no reutiliza los tipos de `rheo-core`: el protocolo es un contrato y no debe cambiar porque cambie el motor. La conversión está en `apps/rheo/src/service.rs`.
5. `rheo-search` no conoce Windows ni los layouts: recibe las aplicaciones y los nombres de quien lo usa. Solo sus pruebas y su ejemplo dependen de `rheo-layout` y `rheo-windows`.
6. Las aplicaciones unen piezas; la lógica que merezca pruebas propias baja a un crate.
7. Al registro de Windows solo escriben `rheo-setup` y `Autostart`, y solo porque el usuario lo pide ([ADR 0025](../adr/0025-instalador-propio.md)).
8. Cargo impide los ciclos. Un cambio en este grafo se refleja aquí en el mismo commit.

Comprobarlo: `cargo tree --workspace --depth 1 -e normal`.

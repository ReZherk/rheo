# Reglas de dependencia

```text
rheo      ─► rheo-core, rheo-config, rheo-ipc, rheo-recovery, rheo-windows
rheoctl   ─► rheo-config, rheo-ipc, rheo-recovery, rheo-windows

rheo-windows   ─► rheo-core
rheo-recovery  ─► rheo-config, rheo-core
rheo-core      ─► rheo-layout
rheo-config    ─► rheo-layout
rheo-layout    ─► (nada)
rheo-ipc       ─► (nada interno)
```

1. `rheo-layout` no depende de nada y `rheo-core` solo de él. Ninguno usa bibliotecas externas.
2. Solo `rheo-windows` depende de `windows-sys` y contiene `unsafe`.
3. `rheo-windows` no conoce configuración, protocolo ni políticas.
4. `rheo-ipc` no reutiliza los tipos de `rheo-core`: el protocolo es un contrato y no debe cambiar porque cambie el motor. La conversión está en `apps/rheo/src/service.rs`.
5. Las aplicaciones unen piezas; la lógica que merezca pruebas propias baja a un crate.
6. Cargo impide los ciclos. Un cambio en este grafo se refleja aquí en el mismo commit.

Comprobarlo: `cargo tree --workspace --depth 1 -e normal`.

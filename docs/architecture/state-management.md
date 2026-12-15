# Gestión del estado

`Engine` (en `rheo-core`) es el único dueño del estado y vive en el hilo principal.

| Dato | Fuente de verdad | Vida |
|---|---|---|
| Ventanas y clasificación | Windows; el motor guarda una foto | Memoria |
| Monitores, foco | Windows | Memoria |
| Modo (`compatible`, `paused`) | Motor | Memoria; al arrancar es `compatible`, o `paused` en modo seguro |
| Reglas | `config.toml` | Memoria, se renueva con `reload` |
| Historial de ejecuciones | `journal.toml` | Disco |

## Reglas

- La foto se puede tirar y reconstruir en cualquier momento (`resync`). Nada que no se pueda recalcular vive solo en ella.
- Solo se guardan ventanas visibles de nivel superior, incluidas las ignoradas, para poder explicar el motivo.
- En pausa, el motor sigue observando pero no actúa: al reanudar, la foto ya está al día.
- Los identificadores de ventana y de monitor no son estables. Nunca se escriben en disco como identidad.
- Los archivos se sustituyen de forma atómica (temporal, sincronizar, renombrar).

Cuando la fase 2 necesite estado propio (árbol de layouts, orden de ventanas), vivirá en `Engine` y `resync` deberá conciliarlo en lugar de borrarlo.

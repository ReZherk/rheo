# Gestión del estado

`Engine` (en `rheo-core`) es el único dueño del estado y vive en el hilo principal.

| Dato | Fuente de verdad | Vida |
|---|---|---|
| Ventanas y clasificación | Windows; el motor guarda una foto | Memoria |
| Monitores, foco | Windows | Memoria |
| Modo (`compatible`, `paused`) | Motor | Memoria; al arrancar es `compatible`, o `paused` en modo seguro |
| Reglas | `config.toml` | Memoria, se renueva con `reload` |
| Orden, monitor asignado y flotantes | Motor | Memoria; se pierden al parar |
| Reparto del espacio elegido por el usuario | Motor, por ventana | Memoria; se pierde al cerrarla o parar |
| Tiling activo y layout de cada monitor | `config.toml` al arrancar; después, la CLI | Memoria |
| Atajos activos | `config.toml` al arrancar; después, la CLI | Memoria |
| Posiciones originales | `windows.toml` | Disco, mientras haya ventanas movidas |
| Historial de ejecuciones | `journal.toml` | Disco |

## Reglas

- La foto se puede tirar y reconstruir en cualquier momento (`resync`). Nada que no se pueda recalcular vive solo en ella.
- Solo se guardan ventanas visibles de nivel superior, incluidas las ignoradas, para poder explicar el motivo.
- En pausa, el motor sigue observando pero no actúa: al reanudar, la foto ya está al día.
- Los identificadores de ventana y de monitor no son estables. Nunca se escriben en disco como identidad.
- Los archivos se sustituyen de forma atómica (temporal, sincronizar, renombrar).

`resync` reconstruye la foto, pero **conserva** el orden del mosaico y las ventanas flotantes. El monitor asignado a una ventana no sigue a su posición: una ventana demasiado grande para su hueco asomaría en el monitor vecino y saltaría entre ambos.

`reload` solo cambia el tiling si la sección `[tiling]` ha cambiado, y solo activa o apaga los atajos si cambió `keyboard.enabled`, para no deshacer lo elegido con la CLI.

# Gestión del estado

`Engine` (en `rheo-core`) es el único dueño del estado y vive en el hilo principal.

| Dato | Fuente de verdad | Vida |
|---|---|---|
| Ventanas y clasificación | Windows; el motor guarda una foto | Memoria |
| Monitores, foco | Windows | Memoria |
| Modo (`compatible`, `paused`) | Motor | Memoria; al arrancar es `compatible`, o `paused` en modo seguro |
| Reglas | `config.toml` | Memoria, se renueva con `reload` |
| Orden y flotantes | Motor | Memoria; se pierden al parar |
| Uso de cada resultado del lanzador | `rheo-ui` | `launcher.toml`, desde la primera elección |
| Workspace de cada ventana y de cada monitor | Motor | `workspaces.toml`, desde que se usa el primero |
| Reparto del espacio elegido por el usuario | Motor, por ventana | Memoria; se pierde al cerrarla o parar |
| Tiling activo y layout de cada workspace | `config.toml` al arrancar; después, la CLI | Memoria |
| Atajos activos | `config.toml` al arrancar; después, la CLI | Memoria |
| Posiciones originales y ventanas ocultas | `windows.toml` | Disco, mientras las haya |
| Historial de ejecuciones | `journal.toml` | Disco |

## Reglas

- La foto se puede tirar y reconstruir en cualquier momento (`resync`). Nada que no se pueda recalcular vive solo en ella.
- Solo se guardan ventanas de nivel superior visibles u ocultadas por Rheo, incluidas las ignoradas, para poder explicar el motivo.
- En pausa, el motor sigue observando pero no actúa: al reanudar, la foto ya está al día.
- Los identificadores de ventana y de monitor no son estables. En disco van siempre con el proceso al que pertenecen.
- Los archivos se sustituyen de forma atómica (temporal, sincronizar, renombrar).

`resync` reconstruye la foto, pero **conserva** el orden del mosaico y las ventanas flotantes. El workspace de una ventana en mosaico decide su monitor, y no su posición: una ventana demasiado grande para su hueco asomaría en el monitor vecino y saltaría entre ambos.

`reload` solo cambia el tiling si la sección `[tiling]` ha cambiado, y solo activa o apaga los atajos si cambió `keyboard.enabled`, para no deshacer lo elegido con la CLI.

## Ventanas ocultas

Windows describe igual una ventana oculta y una cerrada, así que el motor recuerda cuáles ocultó él y comprueba aparte que existan. Durante medio segundo tras una orden no toma lo que haga la ventana como decisión del usuario: puede estar obedeciendo.

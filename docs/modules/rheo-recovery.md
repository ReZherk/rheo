# rheo-recovery

Código: [crates/rheo-recovery](../../crates/rheo-recovery)

## Propósito

Que Rheo siempre pueda arrancar en un estado utilizable.

## Responsabilidades

Journal de ejecuciones y de ventanas, workspaces de la última ejecución, uso del lanzador, modo seguro, cascada de configuración y su reparación.

## Límites

Guarda qué hay que deshacer, pero no toca ventanas: lo hacen el motor, el vigilante y `rheoctl` con `rheo-windows`. No vigila procesos.

## Arquitectura interna

`journal` (presume el fallo), `window_journal` (posiciones originales y ventanas ocultas), `workspace_store`, `usage_store`, `config_store` (carga, recarga, reparación) y escritura atómica.

## Dependencias

`rheo-config`, `rheo-core`, `serde`, `toml`.

## Interfaz pública

`Journal`, `RunState`, `WindowJournal`, `load_workspaces`, `save_workspaces`, `load_usage`, `save_usage`, `load_config`, `reload_config`, `repair_config`, `STABLE_AFTER`, `FAILURE_LIMIT`.

## Eventos

No aplica.

## Ciclo de vida

`Journal::begin` al arrancar, `mark_stable` a los 60 s, `finish` al salir bien.

## Concurrencia

El motor es el único que escribe el journal mientras vive. El vigilante y `rheoctl recover` lo respetan: el primero, adueñándose del pipe.

## Errores

Cargar nunca falla: degrada e informa en `problem`. No poder escribir el journal se avisa y no impide arrancar.

## Restricciones

Todas las operaciones son idempotentes. Nunca se borra un archivo del usuario: se renombra.

## Pruebas

Unitarias con carpetas temporales, y extremo a extremo matando el motor real.

## Rendimiento

Dos o tres escrituras pequeñas por ejecución, más una por cada grupo de ventanas nuevas en mosaico y hasta cuatro por cambio de workspace.

## Seguridad

Solo escribe en las carpetas de Rheo.

## Estado y limitaciones

Cubre caídas, configuraciones rotas y ventanas movidas u ocultas. Estrategia en el [ADR 0010](../adr/0010-estrategia-de-recuperacion.md) y vigilante en el [ADR 0018](../adr/0018-workspaces-y-watchdog.md).

# rheo-recovery

Código: [crates/rheo-recovery](../../crates/rheo-recovery)

## Propósito

Que Rheo siempre pueda arrancar en un estado utilizable.

## Responsabilidades

Journal de ejecuciones, modo seguro, cascada de configuración y su reparación.

## Límites

No restaura ventanas, porque todavía nada las modifica. No vigila procesos.

## Arquitectura interna

`journal` (presume el fallo), `config_store` (carga, recarga, reparación) y escritura atómica.

## Dependencias

`rheo-config`, `serde`, `toml`.

## Interfaz pública

`Journal`, `RunState`, `load_config`, `reload_config`, `repair_config`, `STABLE_AFTER`, `FAILURE_LIMIT`.

## Eventos

No aplica.

## Ciclo de vida

`Journal::begin` al arrancar, `mark_stable` a los 60 s, `finish` al salir bien.

## Concurrencia

El motor es el único que escribe el journal mientras vive. `rheoctl recover` lo respeta.

## Errores

Cargar nunca falla: degrada e informa en `problem`. No poder escribir el journal se avisa y no impide arrancar.

## Restricciones

Todas las operaciones son idempotentes. Nunca se borra un archivo del usuario: se renombra.

## Pruebas

Unitarias con carpetas temporales, y extremo a extremo matando el motor real.

## Rendimiento

Dos o tres escrituras pequeñas por ejecución.

## Seguridad

Solo escribe en las carpetas de Rheo.

## Estado y limitaciones

Recuperación mínima de la fase 1. Pendiente: registro de posiciones de ventanas (requisito previo de la fase 2) y watchdog. Estrategia en el [ADR 0010](../adr/0010-estrategia-de-recuperacion.md).

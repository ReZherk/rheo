# rheo

Código: [apps/rheo](../../apps/rheo)

## Propósito

El motor residente: une los crates y mantiene el proceso vivo.

## Responsabilidades

Arranque, cierre, bucle de mensajes, respuestas a clientes, registro, proceso vigilante y proceso de la interfaz.

## Límites

Sin `unsafe` ni reglas de negocio. La interfaz gráfica vive en otro proceso, y el motor funciona sin ella.

## Arquitectura interna

`main` (arranque, bucle, hilo de control), `service` (peticiones y conversión al protocolo), `mover` (único lugar que mueve u oculta ventanas, tras anotarlas), `watchdog` (arranca y comprueba el vigilante), `bin/rheo-watchdog` (el vigilante), `ui` (arranca la interfaz, le avisa de los cambios y la reabre una vez si falla), `bin/rheo-ui` (la barra y el lanzador), `logging` (consola y archivo con rotación).

## Dependencias

Todos los crates de Rheo, `tracing`, `tracing-subscriber`.

## Interfaz pública

Ejecutable `rheo [--safe-mode] [--version]`. Códigos de salida: 0 correcto, 1 fallo, 2 uso incorrecto. `rheo-watchdog` y `rheo-ui` no se usan a mano.

## Eventos

Recibe `SourceEvent`, peticiones y la orden de cierre de la consola.

## Ciclo de vida

Descrito en [system-overview.md](../architecture/system-overview.md).

## Concurrencia

Descrita en [threading-model.md](../architecture/threading-model.md).

## Errores

Degrada y avisa siempre que sea seguro. Si no puede anotar posiciones, apaga el tiling y no mueve nada. Sin vigilante o sin journal no oculta ninguna ventana. Sale con error si no puede crear el pipe o deja de recibir eventos.

## Restricciones

Una instancia por sesión y `RHEO_HOME`.

## Pruebas

Extremo a extremo: ciclo de vida, instancia única, configuración rota, caídas repetidas, tiling y workspaces con ventanas reales, muerte del motor y de su árbol de procesos, y atajos con pulsaciones reales.

## Rendimiento

Cifras en [PERFORMANCE.md](../PERFORMANCE.md).

## Seguridad

Se ejecuta sin elevación. El registro no incluye títulos ni pulsaciones, ni siquiera qué atajo se usó.

## Estado y limitaciones

Es una aplicación de consola; funcionará en segundo plano cuando tenga interfaz. Sin inicio automático hasta la fase 9.

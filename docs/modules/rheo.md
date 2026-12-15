# rheo

Código: [apps/rheo](../../apps/rheo)

## Propósito

El motor residente: une los crates y mantiene el proceso vivo.

## Responsabilidades

Arranque, cierre, bucle de mensajes, respuestas a clientes y registro.

## Límites

Sin `unsafe` ni reglas de negocio. Sin interfaz gráfica.

## Arquitectura interna

`main` (arranque, bucle, hilo de control), `service` (peticiones y conversión al protocolo), `mover` (único lugar que mueve ventanas, tras anotarlas), `logging` (consola y archivo con rotación).

## Dependencias

Todos los crates de Rheo, `tracing`, `tracing-subscriber`.

## Interfaz pública

Ejecutable `rheo [--safe-mode] [--version]`. Códigos de salida: 0 correcto, 1 fallo, 2 uso incorrecto.

## Eventos

Recibe `SourceEvent`, peticiones y la orden de cierre de la consola.

## Ciclo de vida

Descrito en [system-overview.md](../architecture/system-overview.md).

## Concurrencia

Descrita en [threading-model.md](../architecture/threading-model.md).

## Errores

Degrada y avisa siempre que sea seguro. Si no puede anotar posiciones, apaga el tiling y no mueve nada. Sale con error si no puede crear el pipe o deja de recibir eventos.

## Restricciones

Una instancia por sesión y `RHEO_HOME`.

## Pruebas

Extremo a extremo: ciclo de vida, instancia única, configuración rota, caídas repetidas, tiling con ventanas reales y atajos con pulsaciones reales.

## Rendimiento

Cifras en [PERFORMANCE.md](../PERFORMANCE.md).

## Seguridad

Se ejecuta sin elevación. El registro no incluye títulos ni pulsaciones, ni siquiera qué atajo se usó.

## Estado y limitaciones

Es una aplicación de consola; funcionará en segundo plano cuando tenga interfaz. Sin inicio automático hasta la fase 9.

# rheo-ipc

Código: [crates/rheo-ipc](../../crates/rheo-ipc)

## Propósito

Definir el contrato entre el motor y sus clientes.

## Responsabilidades

Tipos de petición y respuesta, versión y codificación.

## Límites

No transporta bytes ni decide respuestas.

## Arquitectura interna

Un módulo: mensajes y un sobre con la versión.

## Dependencias

`serde`, `serde_json`.

## Interfaz pública

`Request` (`from_words` lee los comandos de la CLI y de los atajos), `Response`, `encode`, `decode`, `PROTOCOL_VERSION`.

## Eventos

No aplica; la suscripción a eventos llegará con la barra.

## Ciclo de vida

Sin estado.

## Concurrencia

No aplica.

## Errores

`decode` devuelve un mensaje legible. La versión se comprueba antes que el contenido.

## Restricciones

Reglas de compatibilidad en [ipc-protocol.md](../architecture/ipc-protocol.md).

## Pruebas

Unitarias: formato exacto, ida y vuelta, versión ajena y datos corruptos.

## Rendimiento

Irrelevante con el volumen actual.

## Seguridad

Trata la entrada como no fiable. No incluye títulos de ventana.

## Estado y limitaciones

Versión 1, completa para la CLI actual.

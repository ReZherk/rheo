# rheoctl

Código: [apps/rheoctl](../../apps/rheoctl)

## Propósito

Controlar y diagnosticar Rheo desde la terminal.

## Responsabilidades

Enviar peticiones, presentar respuestas, diagnosticar y reparar.

## Límites

No contiene lógica del motor.

## Arquitectura interna

`main` (argumentos, petición, presentación, `recover`) y `doctor` (comprobaciones).

## Dependencias

`rheo-config`, `rheo-ipc`, `rheo-recovery`, `rheo-windows`; `rheo-core` solo en pruebas.

## Interfaz pública

Órdenes en `rheoctl --help`. Códigos de salida: 0 correcto, 1 fallo, 2 uso incorrecto, 3 motor detenido.

## Eventos

No aplica.

## Ciclo de vida

Un proceso por orden.

## Concurrencia

Un solo hilo.

## Errores

Mensajes en stderr. Distingue motor detenido de motor que no responde (plazo de 5 s).

## Restricciones

`doctor` y `recover` deben funcionar siempre sin motor.

## Pruebas

Extremo a extremo con el ejecutable real.

## Rendimiento

Irrelevante: no es residente.

## Seguridad

`doctor` lista los procesos en local solo para detectar otros gestores de ventanas.

## Estado y limitaciones

Sin salida en JSON. Falta `session`, que llegará con su fase. No termina un motor bloqueado, pero `recover` muestra las ventanas que estuviera ocultando.

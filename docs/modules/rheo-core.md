# rheo-core

Código: [crates/rheo-core](../../crates/rheo-core)

## Propósito

Decidir, sin conocer Windows, qué hay en el escritorio y qué debe hacer Rheo con ello.

## Responsabilidades

Estado del escritorio, clasificación de ventanas, modo de funcionamiento y geometría.

## Límites

No llama al sistema operativo, no lee archivos, no registra y no conoce el protocolo.

## Arquitectura interna

`geometry` (rectángulos, monitores), `window` (foto de una ventana), `classify` (reglas, gana la primera que coincide), `engine` (dueño del estado).

## Dependencias

Ninguna.

## Interfaz pública

`Engine`, trait `Platform`, `PlatformEvent`, `Rules`, `Disposition`, `Mode`, `WindowSnapshot`, `Monitor`, `Rect`.

## Eventos

Recibe `PlatformEvent`. No emite: en la fase 2 devolverá las acciones que deba aplicar un ejecutor.

## Ciclo de vida

`Engine::new` enumera todo; `handle` por cada aviso; `resync` reconstruye. No necesita cierre.

## Concurrencia

Un solo hilo. `Engine` no se comparte.

## Errores

No falla: lo que la plataforma no puede informar se trata como ausente.

## Restricciones

Los identificadores no son estables. Coordenadas en píxeles físicos, posiblemente negativas.

## Pruebas

Unitarias, con una plataforma falsa en memoria.

## Rendimiento

Cada aviso cuesta una inspección; `resync`, una por ventana visible.

## Seguridad

Las fotos no incluyen títulos de ventana.

## Estado y limitaciones

Completo para la fase 1. `pause` solo cambia el modo, porque todavía no hay acciones que suspender. La pantalla completa aún no se distingue.

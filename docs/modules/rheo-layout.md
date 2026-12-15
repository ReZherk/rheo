# rheo-layout

Código: [crates/rheo-layout](../../crates/rheo-layout)

## Propósito

Repartir un área entre ventanas y encontrar la vecina en una dirección.

## Responsabilidades

Los siete layouts, sus nombres, los tamaños mínimos, el cambio de tamaño y la navegación geométrica.

## Límites

No sabe qué es una ventana ni un monitor: solo rectángulos y cantidades.

## Arquitectura interna

`rect` (rectángulo) y `lib` (`Layout::arrange`, `neighbor`).

## Dependencias

Ninguna.

## Interfaz pública

`Rect`, `Layout`, `Main` (ventanas y anchura del lado principal), `Slot` (peso y tamaño mínimo de una ventana), `Axis`, `Direction`, `neighbor`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

Funciones puras.

## Errores

No falla: si no cabe la separación, se elimina; si no cabe un píxel por ventana, devuelve una lista vacía. Si los mínimos no caben en una línea, se usan varias; si tampoco, las últimas ventanas comparten un hueco. Solo si no cabe ni una ventana se reparte la falta en proporción.

## Restricciones

Los rectángulos nunca salen del área, y dos de ellos están separados o son idénticos: nunca se tapan a medias. Los nombres de los layouts son un contrato con la configuración y la CLI.

## Pruebas

Por propiedades: miles de combinaciones de área, cantidad, separación, pesos y mínimos.

## Rendimiento

Con 100 ventanas, menos de 13 µs por cálculo, o 57 µs en `bsp`, que suma los mínimos de las ventanas restantes en cada corte. Si no caben, hasta 0,3 ms, porque prueba varios repartos (`examples/bench.rs`). Cambiar un tamaño repite el cálculo varias decenas de veces.

## Seguridad

No aplica.

## Estado y limitaciones

Para añadir un layout: variante, nombre, entrada en `ALL` y su caso en `divide`; las pruebas lo cubren solas. Pendientes: Scrolling y personalizados, que necesitarán estado por ventana.

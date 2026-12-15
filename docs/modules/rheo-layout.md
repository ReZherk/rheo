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

`Rect`, `Layout`, `Slot` (peso y tamaño mínimo de una ventana), `Axis`, `Direction`, `neighbor`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

Funciones puras.

## Errores

No falla: si no cabe la separación, se elimina; si no cabe un píxel por ventana, devuelve una lista vacía. Si los mínimos no caben, se reparte la falta en proporción a ellos.

## Restricciones

Los rectángulos nunca salen del área ni, salvo en `monocle`, se solapan. Los nombres de los layouts son un contrato con la configuración y la CLI.

## Pruebas

Por propiedades: miles de combinaciones de área, cantidad, separación, pesos y mínimos.

## Rendimiento

Con 100 ventanas, entre 0,2 y 7 µs por cálculo; 110 µs en `bsp`, que suma los mínimos de las ventanas restantes en cada corte (`examples/bench.rs`). Cambiar un tamaño repite el cálculo varias decenas de veces.

## Seguridad

No aplica.

## Estado y limitaciones

Para añadir un layout: variante, nombre, entrada en `ALL` y su caso en `divide`; las pruebas lo cubren solas. Pendientes: Scrolling y personalizados, que necesitarán estado por ventana.

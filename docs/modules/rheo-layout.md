# rheo-layout

Código: [crates/rheo-layout](../../crates/rheo-layout)

## Propósito

Repartir un área entre ventanas y encontrar la vecina en una dirección.

## Responsabilidades

Los siete layouts, sus nombres y la navegación geométrica.

## Límites

No sabe qué es una ventana ni un monitor: solo rectángulos y cantidades.

## Arquitectura interna

`rect` (rectángulo) y `lib` (`Layout::arrange`, `neighbor`).

## Dependencias

Ninguna.

## Interfaz pública

`Rect`, `Layout`, `Direction`, `neighbor`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

Funciones puras.

## Errores

No falla: si no cabe la separación, se elimina; si no cabe un píxel por ventana, devuelve una lista vacía.

## Restricciones

Los rectángulos nunca salen del área ni, salvo en `monocle`, se solapan. Los nombres de los layouts son un contrato con la configuración y la CLI.

## Pruebas

Por propiedades: miles de combinaciones de área, cantidad, separación y proporción.

## Rendimiento

Entre 0,2 y 1,5 µs por cálculo con 100 ventanas (`examples/bench.rs`).

## Seguridad

No aplica.

## Estado y limitaciones

Para añadir un layout: variante, nombre, entrada en `ALL` y su caso en `divide`; las pruebas lo cubren solas. Pendientes: Scrolling y personalizados, que necesitarán estado por ventana.

# rheo-launcher

Código: [crates/rheo-launcher](../../crates/rheo-launcher)

## Propósito

Decidir qué muestra el lanzador y qué hace cada resultado.

## Responsabilidades

Reunir aplicaciones, archivos, páginas de Configuración y acciones, calcular, buscar lo escrito, ordenar por uso y convertirlo en una `Scene` y una `Choice`.

## Límites

No conoce Windows, no abre nada, no habla con el motor y no escribe en disco.

## Arquitectura interna

`lib` (estado, búsqueda y colocación) y `calculator` (suma, resta, producto, división, potencia, porcentaje y paréntesis).

Orden: el resultado de una cuenta, lo que se parece a lo escrito y hasta tres archivos. Los archivos pasan delante si lo demás son conjeturas. Un texto que empieza por `>` es una orden y no busca.

## Dependencias

`rheo-ipc`, `rheo-render`, `rheo-search`.

## Interfaz pública

`Launcher`, `Choice`, `Usage`, `WIDTH`, `FIELD`.

## Eventos

No aplica.

## Ciclo de vida

Vive mientras vive `rheo-ui`. Las aplicaciones, los archivos y los iconos llegan más tarde; hasta entonces ofrece lo que tiene, con un símbolo en lugar del icono.

## Concurrencia

Un solo hilo.

## Errores

No falla. Muestra por qué no se pudo hacer algo hasta que el usuario vuelve a escribir.

## Restricciones

Ocho resultados como máximo. El campo de texto lo pone `rheo-windows`, en el lugar que indica `FIELD`.

## Pruebas

Unitarias, y de extremo a extremo en `apps/rheo/tests/launcher.rs`.

## Rendimiento

El de [rheo-search](rheo-search.md) más el repintado.

## Seguridad

Recuerda cuántas veces y qué día se eligió cada resultado, nunca lo escrito, los archivos abiertos, las cuentas ni las órdenes. Con `launcher.history = false` no recuerda nada. Olvida lo que no se usa en 180 días.

## Estado y limitaciones

Completo para la fase 6. No busca dentro de los archivos ni fuera de las carpetas personales, y la calculadora no convierte unidades ni monedas.

# rheo-launcher

Código: [crates/rheo-launcher](../../crates/rheo-launcher)

## Propósito

Decidir qué muestra el lanzador y qué hace cada resultado.

## Responsabilidades

Reunir aplicaciones y acciones, buscar lo escrito, ordenar por uso y convertirlo en una `Scene` y una `Choice`.

## Límites

No conoce Windows, no abre nada, no habla con el motor y no escribe en disco.

## Arquitectura interna

Un solo archivo: estado, búsqueda y colocación.

## Dependencias

`rheo-ipc`, `rheo-render`, `rheo-search`.

## Interfaz pública

`Launcher`, `Choice`, `Usage`, `WIDTH`, `FIELD`.

## Eventos

No aplica.

## Ciclo de vida

Vive mientras vive `rheo-ui`. Las aplicaciones llegan más tarde, y hasta entonces ofrece solo acciones.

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

Recuerda cuántas veces y qué día se eligió cada resultado, nunca lo escrito. Olvida lo que no se usa en 180 días.

## Estado y limitaciones

Faltan archivos, ajustes de Windows, calculadora, iconos de las aplicaciones y poder apagar el historial.

# rheo-bar

Código: [crates/rheo-bar](../../crates/rheo-bar)

## Propósito

Decidir qué muestra la barra y qué hace cada botón.

## Responsabilidades

Convertir el estado del motor en una `Scene`, y sus botones en peticiones.

## Límites

No dibuja, no habla con el motor y no conoce Windows.

## Arquitectura interna

Un solo archivo: contenido, colocación y peticiones.

## Dependencias

`rheo-ipc`, `rheo-render`.

## Interfaz pública

`Content`, `Content::scene`, `Content::request`, `Battery`, `Language`, `HEIGHT`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

Funciones puras.

## Errores

No falla: lo que no cabe no se muestra.

## Restricciones

Cada petición lleva el monitor de su barra. Los nombres para lectores de pantalla dicen también lo que indican los colores.

## Pruebas

Unitarias: sin solapes de 768 a 5120 de ancho, y cada botón hace algo.

## Rendimiento

Sin medir por separado; su coste está dentro del repintado.

## Seguridad

No recibe títulos de ventana.

## Estado y limitaciones

Muestra aplicación, workspaces, tiling, layout, atajos, batería, fecha y hora. En monitores estrechos desaparecen primero los workspaces vacíos. Faltan audio, red, Bluetooth, rendimiento, notificaciones, multimedia, menús, paneles y previsualización, y poder elegir qué se muestra.

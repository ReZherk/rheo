# rheo-render

Código: [crates/rheo-render](../../crates/rheo-render)

## Propósito

Describir lo que Rheo dibuja, sin dibujarlo.

## Responsabilidades

Colores, temas, elementos de una superficie, qué botón hay en un punto y cuál recibe el foco.

## Límites

No conoce Windows, el motor ni el contenido de ninguna superficie.

## Arquitectura interna

`lib` (`Scene`, `Element`, navegación) y `theme` (colores).

## Dependencias

Ninguna.

## Interfaz pública

`Scene`, `Element`, `Image`, `Area`, `Role`, `Attention`, `Step`, `Color`, `Theme`, `SystemColors`, `Language`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

Funciones puras.

## Errores

No falla.

## Restricciones

Una `Scene` es la única fuente para el dibujo, el ratón, el teclado y los lectores de pantalla: nada puede existir solo para uno de ellos.

## Pruebas

Unitarias. El contraste de los temas se calcula sobre fondo blanco y negro, los peores casos de una superficie translúcida.

## Rendimiento

Sin medir por separado; su coste está dentro del repintado.

## Seguridad

No aplica.

## Estado y limitaciones

Solo texto, símbolo, imagen, relleno y borde. De los temas, solo los colores: la tipografía, las esquinas y el desenfoque son fijos.

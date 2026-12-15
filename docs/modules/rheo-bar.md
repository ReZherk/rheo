# rheo-bar

Código: [crates/rheo-bar](../../crates/rheo-bar)

## Propósito

Decidir qué muestra la barra y qué hace cada botón.

## Responsabilidades

Convertir el estado del motor y del equipo en la `Scene` de la barra y de sus paneles, y sus botones en acciones.

## Límites

No dibuja, no habla con el motor, no cambia el equipo y no conoce Windows.

## Arquitectura interna

`lib` (contenido, módulos y colocación) y `panel` (paneles y lo que hace cada fila).

| Panel | Se abre desde | Contiene |
|---|---|---|
| Rheo | Menú de la izquierda | Buscar, pausar, recargar, ocultar la barra, Configuración y cerrar Rheo |
| Ventana | Programa en uso | Maximizar, flotar y cerrar |
| Workspace | Clic derecho o tecla Menú | Sus aplicaciones, ir a él y enviarle la ventana en uso |
| Layout | Layout | Los siete, con el actual marcado |
| Sonido | Volumen | Deslizador, silenciar, mezclador y dispositivos |
| Centro de control | Su símbolo, SUPER+A, `rheoctl control` o el lanzador | Resumen del equipo, red, Bluetooth, tiling, atajos, pausa, volumen, brillo, multimedia, tema y accesos |
| Volumen por aplicación | Centro de control | Deslizador y silenciar de cada una |
| Red, Bluetooth | Su símbolo | Conexión; encender o apagar Bluetooth y dispositivos conectados |
| Multimedia | Lo que suena | Pausar, anterior y siguiente |

## Dependencias

`rheo-core` (estado del equipo), `rheo-ipc`, `rheo-render`.

## Interfaz pública

`Content` (`scene`, `action`, `menu`, `wheel`, `panel`, `panel_action`, `panel_amount`, `panel_name`), `Action`, `Panel`, `Battery`, `HEIGHT`, `PANEL_WIDTH`.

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

Unitarias: sin solapes de 768 a 5120 de ancho, y cada botón de la barra y de los paneles hace algo. De extremo a extremo, en `apps/rheo/tests/bar.rs`.

## Rendimiento

Sin medir por separado; su coste está dentro del repintado.

## Seguridad

No recibe títulos de ventana. El nombre de la red, lo que suena y los dispositivos conectados se muestran, y nunca se registran ni se guardan.

## Estado y limitaciones

Completo para la fase 5, con estos límites:

- En monitores estrechos desaparecen primero los módulos prescindibles y después los workspaces vacíos.
- Las notificaciones las muestra Windows: leerlas exige un programa empaquetado.
- La «previsualización» de un workspace es la lista de sus aplicaciones: Windows no ofrece miniaturas de ventanas ocultas.
- No integra los menús de cada aplicación ni automatizaciones.
- El brillo solo alcanza a la pantalla integrada, y no molestar lo cambia Configuración ([ADR 0022](../adr/0022-centro-de-control.md)).

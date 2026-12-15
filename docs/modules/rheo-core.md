# rheo-core

Código: [crates/rheo-core](../../crates/rheo-core)

## Propósito

Decidir, sin conocer Windows, qué hay en el escritorio y qué debe hacer Rheo con ello.

## Responsabilidades

Estado del escritorio, clasificación de ventanas, modo, orden del mosaico, foco direccional, reparto del espacio, workspaces y plan de colocación.

## Límites

No llama al sistema operativo, no lee archivos, no registra y no conoce el protocolo.

## Arquitectura interna

`geometry` (monitores), `window` (foto y posición original), `classify` (reglas, gana la primera que coincide), `tiling` (ajustes y datos del mosaico), `workspace` (datos de los workspaces), `engine` (dueño del estado).

## Dependencias

`rheo-layout`.

## Interfaz pública

`Engine`, `Preset`, `WorkspaceInfo`, `WorkspaceState`, `Veil`, `Relocation`, `FocusWish`, `WindowIdentity`, `Tiling`, `Placement`, `OriginalWindow`, trait `Platform`, `PlatformEvent`, `Rules`, `Disposition`, `Mode`, `WindowSnapshot`, `Monitor`, `Rect`, `Computer` y sus partes (estado del equipo), `Order`.

## Eventos

Recibe `PlatformEvent`. No emite: `plan` devuelve las ventanas que deben moverse, y quien llama las mueve o las rechaza con `reject`. Igual `veil`, con las que hay que mostrar u ocultar, y `reject_hiding`.

## Ciclo de vida

`Engine::new` enumera todo; `handle` por cada aviso, que devuelve si puede haber algo que hacer; `resync` reconstruye. No necesita cierre.

## Concurrencia

Un solo hilo. `Engine` no se comparte.

## Errores

No falla: lo que la plataforma no puede informar se trata como ausente.

## Restricciones

Los identificadores no son estables. Coordenadas en píxeles físicos, posiblemente negativas.

## Pruebas

Unitarias, con una plataforma falsa en memoria.

## Rendimiento

Cada aviso cuesta una inspección; `resync`, una por ventana visible; `plan`, una por ventana en mosaico.

## Seguridad

Las fotos no incluyen títulos de ventana.

## Estado y limitaciones

Tiling funcional. Cada workspace tiene su layout, y cada ventana su parte del espacio y su lado en `master-stack`, que no se guardan al parar. Las ventanas ignoradas no pertenecen a ningún workspace. El tamaño mínimo se pregunta una vez por ventana, y de nuevo si cambian los monitores. No hay reglas para flotar por aplicación. Desde el escritorio o una ventana ignorada, cualquier flecha lleva al mosaico. Salir de pantalla completa no se detecta hasta el siguiente aviso.

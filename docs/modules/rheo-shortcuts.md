# rheo-shortcuts

Código: [crates/rheo-shortcuts](../../crates/rheo-shortcuts)

## Propósito

Decir con palabras qué hace cada atajo y componer la guía que los muestra.

## Responsabilidades

Describir y agrupar las acciones, escribir un atajo como en el teclado, saber para qué usa Windows los más comunes y colocar la guía.

## Límites

No sabe cuándo se mantiene SUPER ([rheo-input](rheo-input.md)), no lee los atajos en uso (se los dan) ni los cambia ([rheo-settings](rheo-settings.md)).

## Arquitectura interna

`words` (textos y grupos) y `guide` (la guía).

## Dependencias

`rheo-config`, `rheo-input`, `rheo-ipc`, `rheo-layout`, `rheo-render` y `rheo-search`, de donde salen los nombres de las acciones.

## Interfaz pública

`describe`, `Group`, `chord_text`, `key_text`, `used_by_windows`, `guide`, `Guide`, `Around`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

No aplica.

## Errores

No produce. Una acción sin nombre propio se describe como «Cambiar un ajuste».

## Restricciones

La guía muestra como mucho 28 líneas; las demás se cuentan al final.

## Pruebas

Cada atajo predeterminado tiene un texto distinto en los dos idiomas; las familias de flechas y números ocupan una línea solo si están completas; nada se solapa ni se sale.

## Rendimiento

Se compone al mostrarse; no hay trabajo en reposo.

## Seguridad

De un programa solo muestra el nombre del ejecutable, no sus argumentos.

## Estado y limitaciones

En uso. La lista de atajos de Windows está escrita a mano y no es completa.

# rheo-settings

Código: [crates/rheo-settings](../../crates/rheo-settings)

## Propósito

Decidir qué muestra la ventana de ajustes y qué cambia cada control.

## Responsabilidades

Colocar las cinco páginas (al iniciar, apariencia, ventanas, barra y lanzador), reflejar la configuración leída y convertir cada clic o deslizador en una clave y un valor.

## Límites

No conoce Windows, no lee ni escribe archivos y no habla con el motor: eso lo hace `rheo-ui`. No tiene ajustes propios.

## Arquitectura interna

`lib`: `Settings` (estado) y `Sheet` (colocación). Los controles salen de la misma función que sus acciones, así que no pueden desajustarse.

## Dependencias

`rheo-config`, `rheo-ipc`, `rheo-layout`, `rheo-render`.

## Interfaz pública

`Settings`, `Action`, `WIDTH`, `HEIGHT`.

## Eventos

No aplica.

## Ciclo de vida

Vive con `rheo-ui`. Lee el archivo al abrirse la ventana y cada vez que el motor recarga.

## Concurrencia

Ninguna.

## Errores

Un rechazo del motor se muestra en la parte inferior de la ventana y el archivo queda como estaba.

## Restricciones

La ventana tiene un tamaño fijo: cada página debe caber en 640 × 470 unidades en español y en inglés, y una prueba lo exige.

## Pruebas

Nada se solapa ni se sale en ningún idioma; todo lo que piden los controles lo acepta el archivo real de ejemplo; los deslizadores solo guardan al soltarlos.

## Rendimiento

Colocar una página es inmediato; lo que cuesta es guardar ([medidas](../PERFORMANCE.md)).

## Seguridad

Solo puede pedir las claves escritas en su código, y el motor valida cada cambio.

## Estado y limitaciones

En uso.

- El orden de los módulos de la barra, los atajos, los workspaces y las listas de aplicaciones se cambian en el archivo.
- El deslizador de separación llega a 100; el archivo admite 200.

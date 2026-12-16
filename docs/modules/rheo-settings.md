# rheo-settings

Código: [crates/rheo-settings](../../crates/rheo-settings)

## Propósito

Decidir qué muestra la ventana de ajustes y qué cambia cada control.

## Responsabilidades

Colocar las seis páginas (al iniciar, apariencia, ventanas, barra, lanzador y atajos), reflejar la configuración leída y convertir cada clic o deslizador en cambios de clave y valor.

## Límites

No conoce Windows, no lee ni escribe archivos y no habla con el motor: eso lo hace `rheo-ui`. No tiene ajustes propios.

## Arquitectura interna

`lib`: `Settings` (estado) y `Sheet` (colocación). `shortcuts`: la lista de atajos y su editor ([ADR 0023](../adr/0023-asistente-de-atajos.md)). Los controles salen de la misma función que sus acciones, así que no pueden desajustarse.

## Dependencias

`rheo-config`, `rheo-input`, `rheo-ipc`, `rheo-layout`, `rheo-render`, `rheo-shortcuts`.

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

Nada se solapa ni se sale en ningún idioma; todo lo que piden los controles lo acepta el archivo real de ejemplo; los deslizadores solo guardan al soltarlos; un atajo se cambia, se quita y vuelve al original, y se avisa de lo ocupado o imposible.

## Rendimiento

Colocar una página es inmediato; lo que cuesta es guardar ([medidas](../PERFORMANCE.md)).

## Seguridad

Solo puede pedir las claves de su código y las de los atajos, y el motor valida cada cambio. Solo mira una tecla cuando el usuario ha pedido elegirla.

## Estado y limitaciones

En uso.

- Cambia atajos de acciones que ya existen; uno nuevo para abrir un programa se escribe en el archivo.
- El orden de los módulos de la barra, los workspaces y las listas de aplicaciones se cambian en el archivo.
- El deslizador de separación llega a 100; el archivo admite 200.

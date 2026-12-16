# rheo-setup

Código: [apps/rheo-setup](../../apps/rheo-setup)

## Propósito

Instalar, actualizar y quitar Rheo para el usuario actual.

## Responsabilidades

Comprobar y copiar los programas, parar el motor y volver a abrirlo, volver a la versión anterior si la nueva falla, la entrada del menú Inicio, la de «Aplicaciones instaladas» y la limpieza.

## Límites

No pide administrador, no descarga nada y no decide qué se enciende en Rheo.

## Arquitectura interna

`package` (los archivos que viajan tras el programa), `places` (dónde va cada cosa), `install` (instalar y desinstalar) y `main` (argumentos y ventanas). `examples/pack.rs` crea el instalador.

## Dependencias

`rheo-config`, `rheo-ipc`, `rheo-recovery`, `rheo-render` (idioma) y `rheo-windows`.

## Interfaz pública

Ejecutable `rheo-setup [--quiet] [--uninstall [--forget]]`. Códigos de salida: 0 correcto o cancelado, 1 fallo, 2 uso incorrecto.

## Eventos

No aplica.

## Ciclo de vida

Termina al acabar. Tras desinstalar, `cmd.exe` borra el último archivo.

## Concurrencia

Un solo hilo.

## Errores

Cada fallo dice qué pasó y deja lo que había. Si el motor no responde, no cambia nada y pide terminarlo.

## Restricciones

Windows 11. Con `RHEO_HOME`, programas, menú y registro van a lugares aislados, para las pruebas.

## Pruebas

El instalador real, aislado: instalar, actualizar con Rheo en marcha, versión que no arranca, versión que no contesta, instalador dañado, desinstalar conservando y borrando los ajustes, y archivos ajenos en la carpeta.

## Rendimiento

Actualizar con Rheo en marcha tardó entre 0,7 y 0,9 s en dos veces, compilado en *release*. El instalador ocupa 6,7 MB.

## Seguridad

Solo acepta los nombres de archivo de Rheo, que se convierten en rutas. Sin firma digital.

## Estado y limitaciones

En uso. Sin actualizaciones por internet ([ADR 0025](../adr/0025-instalador-propio.md)).

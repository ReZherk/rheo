# rheo-dock

Código: [crates/rheo-dock](../../crates/rheo-dock)

## Propósito

Decidir qué muestra el dock y qué hace cada icono.

## Responsabilidades

Reunir los programas fijos y los abiertos, mantenerlos en su sitio, recordar qué ventana se usó antes, colocar los iconos, su marca y el nombre, y componer el menú del clic derecho.

## Límites

No conoce Windows ni el motor: recibe las ventanas como números y los programas como textos que los distinguen. De qué programa es cada ventana lo averigua [rheo-windows](rheo-windows.md); quien cumple las acciones es `rheo-ui`.

## Arquitectura interna

Un solo archivo: `Dock` guarda el estado y de él salen la escena y las acciones.

## Dependencias

`rheo-render`.

## Interfaz pública

`Dock` (`set_kept`, `set_windows`, `unknown`, `describe`, `scene`, `press`, `menu`, `menu_action`), `Action`, `HEIGHT`, `RESERVED`, `ICON`.

## Eventos

No aplica.

## Ciclo de vida

Existe mientras el dock está a la vista; al ocultarlo se descarta con sus iconos.

## Concurrencia

No aplica: los nombres y los iconos llegan ya leídos.

## Errores

No produce. Sin icono se ve la inicial.

## Restricciones

Los iconos encogen de 48 a 30 unidades cuando no caben; después, los últimos abiertos no se muestran.

## Pruebas

Orden, marcas, todo dentro y sin solapes con hasta 62 programas, qué hace cada clic, menú, y que nada cambie de sitio bajo el ratón. Con ventanas reales, `apps/rheo/tests/dock.rs`.

## Rendimiento

Se compone solo cuando cambia algo o el ratón pasa de un icono a otro. Cifras en [PERFORMANCE.md](../PERFORMANCE.md).

## Seguridad

No ve títulos de ventanas, solo nombres de programas, y no los guarda salvo los que el usuario fija.

## Estado y limitaciones

En uso. Solo en el monitor principal; no se puede cambiar el orden arrastrando, sino en `dock.apps`, ni llegar a él con un atajo: con el teclado están el lanzador y los atajos de foco. Decisiones en el [ADR 0024](../adr/0024-dock.md).

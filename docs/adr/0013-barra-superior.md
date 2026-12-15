# ADR 0013: Barra como AppBar

- **Estado:** Propuesta
- **Fecha:** 2026-12-15

## Contexto

Rheo Bar ocupa la parte superior de cada monitor y las ventanas no deben quedar debajo.

## Problema

Reservar espacio de forma compatible con Windows y con aplicaciones que no conocen Rheo.

## Alternativas evaluadas

- **Ventana siempre visible sin reserva:** las ventanas maximizadas quedarían tapadas.
- **`SPI_SETWORKAREA`:** cambia el área de trabajo, pero compite con Explorer.
- **AppBar (`SHAppBarMessage`):** mecanismo documentado que coordina el espacio con la barra de tareas.

## Decisión

Una AppBar por monitor, en el borde superior, que cede ante aplicaciones a pantalla completa. Los menús globales de aplicaciones se ofrecerán solo donde UI Automation o Win32 lo permitan, con acciones de ventana como alternativa.

## Justificación

Windows ajusta el área de trabajo, y tanto Rheo como el resto de aplicaciones la respetan.

## Consecuencias

El motor detecta el cambio por `WM_SETTINGCHANGE` y no necesita conocer la barra.

## Riesgos

Hay que comprobar qué ocurre con el espacio reservado si el proceso muere sin enviar `ABM_REMOVE`, y el comportamiento con varios monitores y DPI distintos.

## Decisiones relacionadas

[0012](0012-renderizado-nativo.md), [0006](0006-reversibilidad.md)

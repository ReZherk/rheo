# ADR 0013: Barra como AppBar

- **Estado:** Aceptada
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

- *Comprobado el 2026-12-15:* si el proceso muere sin enviar `ABM_REMOVE`, Windows libera el espacio en menos de 100 ms. Con dos monitores, cada barra reserva el suyo.
- Reservar el espacio hace que Windows recoloque el escritorio: entre 1 y 2 s con muchas ventanas abiertas. La barra se dibuja antes.
- Escalas distintas en cada monitor: sin probar.

## Decisiones relacionadas

[0012](0012-renderizado-nativo.md), [0006](0006-reversibilidad.md)

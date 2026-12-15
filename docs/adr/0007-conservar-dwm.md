# ADR 0007: Conservar DWM

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

En Linux, Hyprland y Niri son compositores. En Windows lo es DWM, y no existe API pública para reemplazarlo.

## Problema

Delimitar qué efectos visuales puede prometer Rheo.

## Alternativas evaluadas

- **Reemplazar DWM:** inviable con APIs públicas.
- **Inyectar código en DWM:** frágil, inseguro y contrario a los principios.
- **Trabajar sobre DWM:** políticas de ventanas más superficies propias.

## Decisión

DWM sigue siendo el compositor. Rheo decide posiciones y dibuja sus propias superficies. Bordes y esquinas de ventanas ajenas solo mediante atributos públicos de DWM, si se comprueba que funcionan entre procesos.

## Justificación

Es la única vía soportada y estable.

## Consecuencias

Las animaciones de ventanas ajenas serán opcionales y limitadas; las de superficies propias pueden ser fluidas.

## Riesgos

Expectativas de paridad con Hyprland. La documentación de usuario debe explicar la diferencia.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0012](0012-renderizado-nativo.md)

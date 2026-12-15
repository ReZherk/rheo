# ADR 0002: Solo APIs públicas, con `windows-sys` y `unsafe` aislado

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Otros gestores usan interfaces COM internas del shell para ocultar ventanas o controlar escritorios virtuales. Cambian sin aviso entre versiones de Windows.

## Problema

Qué superficie de Windows usar y cómo acceder a ella desde Rust.

## Alternativas evaluadas

- **APIs privadas:** más capacidades; se rompen con actualizaciones.
- **Crate `windows`:** envoltorios cómodos y COM; más tiempo de compilación.
- **Crate `windows-sys`:** declaraciones sin coste; sin COM ni envoltorios seguros.
- **Declaraciones propias:** sin dependencia, pero con errores de firma garantizados.

## Decisión

Solo APIs documentadas. Se accede con `windows-sys`, exclusivamente desde `rheo-windows`, único crate donde se permite `unsafe`. Cada bloque lleva un comentario `SAFETY` y Clippy lo exige. El crate `windows` se incorporará cuando haga falta COM (Direct2D, UI Automation, audio).

## Justificación

Ninguna función de las fases 1 a 3 necesita COM. Concentrar `unsafe` en un crate hace posible revisarlo entero.

## Consecuencias

Algunas capacidades de otros productos no estarán disponibles, y se documentará por qué. Nuestros envoltorios hay que escribirlos y probarlos.

## Riesgos

Una función deseada puede no tener API pública. En ese caso se ofrece una alternativa o se declara no disponible; usar una API privada exigiría otro ADR y que fuese opcional.

## Decisiones relacionadas

[0001](0001-uso-de-rust.md), [0007](0007-conservar-dwm.md), [0009](0009-estrategia-de-workspaces.md)

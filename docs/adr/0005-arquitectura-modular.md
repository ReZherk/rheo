# ADR 0005: Cargo Workspace que crece por necesidad

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La especificación propone 17 crates y 3 aplicaciones como estructura orientativa y pide evitar paquetes vacíos.

## Problema

Separar responsabilidades sin pagar abstracciones antes de tiempo.

## Alternativas evaluadas

- **Un solo crate:** rápido al principio; nada impide mezclar `unsafe`, políticas e interfaz.
- **Los 17 crates desde el inicio:** límites inventados antes de conocer el problema.
- **Pocos crates con límites reales**, y añadir otros al empezar su fase.

## Decisión

Cinco crates (`rheo-core`, `rheo-config`, `rheo-ipc`, `rheo-recovery`, `rheo-windows`) y dos aplicaciones. Frente a la propuesta: `rheo-platform` es el trait `Platform` de `rheo-core`; `rheo-monitor` son tipos de `rheo-core` más lectura en `rheo-windows`; `rheo-cli` es `apps/rheoctl`.

## Justificación

Cada límite actual protege algo concreto: pureza, `unsafe`, contrato de protocolo, esquema y arranque seguro.

## Consecuencias

Un crate nuevo necesita código que lo use, su documento en `docs/modules/` y una línea en [dependency-rules.md](../architecture/dependency-rules.md).

## Riesgos

`rheo-core` puede crecer demasiado. La geometría de layouts saldrá a `rheo-layout` en la fase 2.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0015](0015-politica-de-documentacion.md)

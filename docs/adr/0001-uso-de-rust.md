# ADR 0001: Rust como lenguaje principal

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Rheo es un proceso residente que convive todo el día con el usuario y llama intensivamente a Win32.

## Problema

Elegir un lenguaje con bajo consumo, buen acceso a Win32 y pocos fallos de memoria. El creador del proyecto fijó Rust como requisito; aquí se registra por qué es viable.

## Alternativas evaluadas

- **C++:** acceso directo a Win32, pero sin seguridad de memoria.
- **C# / .NET:** productivo; añade un runtime y recolección de basura al proceso residente.
- **Rust:** seguridad de memoria, sin runtime y con bindings mantenidos por Microsoft.

## Decisión

Rust estable, edición 2024, objetivo `x86_64-pc-windows-msvc`. La versión mínima declarada es la que se prueba (1.99).

## Justificación

Cumple los objetivos de memoria y arranque con margen (ver [PERFORMANCE.md](../PERFORMANCE.md)) y permite concentrar el riesgo en un único crate.

## Consecuencias

Se necesitan las Build Tools de Visual Studio para enlazar. Las interfaces gráficas tendrán menos bibliotecas maduras disponibles.

## Riesgos

Curva de aprendizaje para colaboradores. Se mitiga manteniendo la lógica en crates pequeños y sin `unsafe`.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0014](0014-politica-de-dependencias.md)

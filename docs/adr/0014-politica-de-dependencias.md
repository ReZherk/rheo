# ADR 0014: Dependencias mínimas y auditadas

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Cada dependencia añade riesgo de seguridad, mantenimiento, tamaño y tiempo de compilación.

## Problema

Decidir qué merece ser dependencia y cómo vigilarlo.

## Alternativas evaluadas

- **Ninguna:** obligaría a escribir analizadores de TOML y JSON.
- **Sin restricciones:** crecimiento incontrolado.
- **Lista corta justificada y verificada en CI.**

## Decisión

Dependencias directas admitidas:

| Crate | Motivo |
|---|---|
| `serde`, `toml` | Configuración |
| `serde_json` | IPC |
| `tracing`, `tracing-subscriber` | Registro estructurado, con las funciones mínimas |
| `windows-sys` | Win32 |
| `windows` | COM, que `windows-sys` no ofrece ([ADR 0002](0002-apis-publicas-de-windows.md)). Solo en `rheo-windows` y con las funciones imprescindibles. La primera necesidad es listar las aplicaciones instaladas |

Todo lo demás se escribe si es pequeño (argumentos de la CLI, rotación del registro, errores). Una dependencia nueva exige justificarla aquí o en otro ADR, desactivar sus funciones innecesarias y medir. `cargo-deny` comprueba vulnerabilidades, licencias, duplicados y origen.

## Justificación

Son bibliotecas estándar de facto, con mantenimiento activo y licencias permisivas.

## Consecuencias

Algo más de código propio, con sus pruebas. `Cargo.lock` se versiona y Dependabot propone actualizaciones mensuales.

## Riesgos

Reescribir algo que una biblioteca haría mejor. Si el código propio crece o acumula fallos, se reconsidera.

## Decisiones relacionadas

[0001](0001-uso-de-rust.md), [0002](0002-apis-publicas-de-windows.md)

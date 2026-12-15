# ADR 0004: Configuración TOML estricta y versionada

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La configuración la editarán personas, y más adelante también una interfaz gráfica.

## Problema

Elegir un formato legible y evitar que un error pase inadvertido o impida arrancar.

## Alternativas evaluadas

- **JSON:** sin comentarios y poco cómodo a mano.
- **YAML:** ambiguo en tipos y sangría.
- **Lenguaje propio o scripts:** potente; difícil de validar y de editar desde una interfaz.
- **TOML:** legible, con comentarios y tipos claros.

## Decisión

TOML con `schema_version`. El archivo es opcional, todo tiene valor predeterminado y las claves desconocidas son errores. La versión se comprueba antes que el contenido. Solo existen opciones que ya hacen algo.

## Justificación

Rechazar claves desconocidas convierte una errata en un mensaje con línea y nombre, en vez de en una opción ignorada.

## Consecuencias

Cada cambio incompatible exige subir la versión y escribir su migración; aún no existe ninguna porque solo hay versión 1. Un archivo de una versión más nueva se rechaza con un mensaje claro.

## Riesgos

Los ajustes gráficos deben conservar los comentarios del usuario: resuelto con `toml_edit` en el [ADR 0021](0021-ajustes-y-temas.md).

## Decisiones relacionadas

[0010](0010-estrategia-de-recuperacion.md)

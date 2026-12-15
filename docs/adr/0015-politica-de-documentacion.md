# ADR 0015: Docs as Code, en español

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

El proyecto lo desarrollarán personas y agentes que no comparten memoria entre sesiones. Su creador trabaja en español; el ecosistema Rust, en inglés.

## Problema

Que el repositorio baste para continuar, y fijar el idioma.

## Alternativas evaluadas

- **Wiki o documentos externos:** se separan del código y quedan obsoletos.
- **Todo en inglés:** más alcance; peor para quien hoy dirige el proyecto.
- **Todo en español:** incómodo en identificadores y API.
- **Mixto**, con una frontera clara.

## Decisión

Documentación en el repositorio, en español. Código, comentarios, commits, CLI y registros, en inglés. Nombres de archivo en inglés, salvo los ADR. Cada tema tiene un único documento y los demás enlazan. `scripts/check-docs.ps1` comprueba enlaces, estructura de los ADR y que cada crate tenga su documento.

## Justificación

Revisar documentación y código en el mismo cambio es lo que la mantiene cierta.

## Consecuencias

Cada cambio cuesta algo más. Traducir al inglés será una decisión al abrir el proyecto a colaboradores.

## Riesgos

Documentación extensa que nadie lee. Se prefiere corta, y se borra lo que deja de ser cierto.

## Decisiones relacionadas

[0005](0005-arquitectura-modular.md)

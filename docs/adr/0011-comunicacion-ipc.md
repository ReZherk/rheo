# ADR 0011: Pipe con nombre y JSON por líneas

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La CLI, y más adelante la barra y los ajustes, deben hablar con el motor.

## Problema

Un canal local, rápido, versionado y accesible solo para el usuario.

## Alternativas evaluadas

- **TCP en localhost:** accesible para cualquier usuario del equipo y sujeto al cortafuegos.
- **`WM_COPYDATA`:** limitado y sin control de acceso propio.
- **COM / RPC:** potente y pesado.
- **Pipe con nombre:** control de acceso del sistema y sin puertos.
- Formato: **binario** (compacto, opaco) o **JSON** (depurable, `serde` ya presente).

## Decisión

Pipe por sesión con ACL para el usuario actual, sin clientes remotos. Un mensaje JSON por línea, una petición por conexión y versión en cada mensaje. E/S solapada con plazos. El pipe sirve también de cerrojo de instancia única.

## Justificación

Es el mecanismo nativo con seguridad por usuario. Una petición por conexión elimina el estado de sesión. El coste de JSON es irrelevante con mensajes pequeños y poco frecuentes.

## Consecuencias

Los clientes se atienden de uno en uno. La barra necesitará recibir eventos: exigirá una suscripción y probablemente la versión 2 del protocolo.

## Riesgos

Un cliente lento retrasa a otros hasta 2 s por sentido. Aceptable para una CLI; revisar en la fase 5.

## Decisiones relacionadas

[0003](0003-arquitectura-orientada-a-eventos.md), [0010](0010-estrategia-de-recuperacion.md)

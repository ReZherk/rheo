# ADR 0003: Eventos como avisos y un único dueño del estado

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Windows notifica cambios de ventanas de forma asíncrona, y los identificadores se reciclan.

## Problema

Mantener una imagen correcta del escritorio sin polling ni condiciones de carrera.

## Alternativas evaluadas

- **Polling:** simple; gasta CPU y reacciona tarde.
- **Eventos con datos:** los datos pueden estar caducados al procesarse.
- **Eventos como avisos:** cada aviso provoca una consulta del estado real.
- **Estado compartido con `Mutex`** frente a **un hilo dueño con mensajes**.

## Decisión

`SetWinEventHook` fuera de contexto, con rangos estrechos. Los eventos solo identifican qué mirar y el motor reinspecciona. Todo el estado pertenece al hilo principal, que recibe mensajes por un canal.

## Justificación

La reacción es idempotente y tolera duplicados, desorden y reciclado de identificadores. Sin bloqueos compartidos no hay interbloqueos. En reposo el consumo medido es nulo.

## Consecuencias

Cada evento cuesta unas consultas a Windows. El motor es comprobable con una plataforma falsa.

## Riesgos

Windows puede no avisar de algo, como al maximizar. `resync` reconstruye todo, y se usa cuando la respuesta debe ser exacta.

## Decisiones relacionadas

[0005](0005-arquitectura-modular.md), [0011](0011-comunicacion-ipc.md)

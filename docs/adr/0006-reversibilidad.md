# ADR 0006: Escribir la reversión antes de actuar

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Rheo moverá ventanas ajenas, interceptará atajos y, en modo inmersivo, ocultará la barra de tareas. Puede morir en cualquier instante.

## Problema

Garantizar que siempre se puede volver al escritorio original, incluso tras un cierre forzado.

## Alternativas evaluadas

- **Deshacer al salir:** no funciona si el proceso muere.
- **Punto de restauración de Windows:** desproporcionado y requiere administrador.
- **Registro previo en disco:** anotar el estado original antes del primer cambio.

## Decisión

Preferir efectos que desaparecen solos con el proceso, como los hooks. Para el resto, anotar en disco el estado original **antes** de modificarlo; `pause`, `stop`, el siguiente arranque y `rheoctl recover` lo aplican. Restaurar es idempotente. Sin cambios en el registro de Windows sin autorización explícita.

## Justificación

Es la única opción que sobrevive a un cierre forzado sin privilegios.

## Consecuencias

Hoy Rheo no modifica nada, así que no hay registro de ventanas. Es **requisito de entrada** de la fase 2: ninguna llamada que mueva ventanas puede llegar antes.

## Riesgos

Los `HWND` se reciclan. Antes de restaurar habrá que comprobar también el proceso y su hora de inicio.

## Decisiones relacionadas

[0010](0010-estrategia-de-recuperacion.md), [0009](0009-estrategia-de-workspaces.md)

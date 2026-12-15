# ADR 0010: Journal que presume el fallo y modo seguro

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Rheo arrancará con la sesión. Un fallo al iniciar podría repetirse en cada inicio.

## Problema

Detectar bucles de fallos y volver a un estado utilizable sin depender de código que se ejecute durante la caída.

## Alternativas evaluadas

- **Capturar el fallo** con un manejador: no cubre cierres forzados ni cortes de luz.
- **Servicio de Windows:** robusto; requiere administrador.
- **Watchdog desde el principio:** otro proceso residente sin nada que proteger todavía.
- **Presumir el fallo:** anotar cada arranque como fallido y borrarlo si demuestra ser sano.

## Decisión

1. Al arrancar se incrementa `failed_runs`. Vuelve a cero tras 60 s estables o un cierre limpio.
2. Con 3 fallos seguidos se entra en **modo seguro**: valores predeterminados y en pausa. También con `rheo --safe-mode`.
3. La configuración cae en cascada: archivo, última válida, valores predeterminados. Nunca impide arrancar.
4. `rheoctl recover` es idempotente y no necesita el motor. Aparta la configuración rota sin borrarla.
5. El watchdog se añade cuando existe un efecto que sobrevive al proceso: llegó en la fase 4 ([ADR 0018](0018-workspaces-y-watchdog.md)).

## Justificación

El camino de fallo no ejecuta código, así que no puede fallar. Está probado matando el proceso real.

## Consecuencias

Un corte de luz durante el primer minuto cuenta como fallo; hacen falta tres seguidos para notarlo. Un journal dañado se trata como limpio.

## Riesgos

Un bloqueo, a diferencia de una caída, no se detecta solo: `rheoctl doctor` informa de que el motor no responde y hay que terminarlo a mano. El watchdog actúa entonces, no antes.

## Decisiones relacionadas

[0004](0004-configuracion-toml.md), [0006](0006-reversibilidad.md), [0011](0011-comunicacion-ipc.md)

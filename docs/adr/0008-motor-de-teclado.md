# ADR 0008: Hook de bajo nivel en un hilo dedicado

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La tecla Windows debe actuar como SUPER y los atajos de Rheo sustituyen a varios del sistema.

## Problema

Windows reserva las combinaciones con la tecla Windows. Al probarlo (2026-12-15, build 26200), `RegisterHotKey` devolvió el error 1409 para **todos** los atajos SUPER propuestos que se probaron, y para Alt+Tab.

## Alternativas evaluadas

- **`RegisterHotKey`:** sencillo y seguro, pero no puede tomar los atajos propuestos.
- **`WH_KEYBOARD_LL`:** puede suprimir teclas; Windows lo elimina en silencio si tarda.
- **Raw Input:** recomendado por Microsoft para observar, pero no puede suprimir.
- **Driver o remapeo en el registro:** persistente y con privilegios; prohibido por la especificación.
- **Cambiar SUPER por Win+Ctrl+Alt:** está libre, pero empeora la experiencia.

## Decisión

`WH_KEYBOARD_LL` en un hilo exclusivo que solo consulta una tabla inmutable y envía un mensaje. `RegisterHotKey` se reserva para un atajo de emergencia independiente del hook. En pausa, el hook se retira, no se ignora.

## Justificación

Es el único mecanismo soportado, sin privilegios, capaz de suprimir los atajos del sistema. Desaparece con el proceso, así que matar Rheo devuelve el teclado.

## Consecuencias

Al pulsar y soltar SUPER hay que decidir si se abre Inicio, lo que probablemente exija insertar una tecla neutra. El hook ve todas las teclas: el código no puede almacenarlas ni registrarlas, y debe haber una prueba que lo vigile.

## Riesgos

- Eliminación silenciosa por superar el límite (máximo 1 s): hacen falta medición y reinstalación.
- Antivirus que sospechen de hooks globales: firmar los binarios en la fase 9.
- Sin efecto sobre ventanas elevadas, por verificar.
- *Actualizado el 2026-12-15:* el prototipo confirmó esta decisión; el [ADR 0017](0017-atajos-sin-estado-y-foco.md) la completa.

## Decisiones relacionadas

[0006](0006-reversibilidad.md), [0010](0010-estrategia-de-recuperacion.md)

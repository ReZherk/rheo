# ADR 0017: Atajos sin estado y derecho al foco

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

El [ADR 0008](0008-motor-de-teclado.md) eligió el hook de bajo nivel y dejó pendiente un prototipo. Al hacerlo aparecieron decisiones que aquel no cubría.

## Problema

Interceptar solo los atajos, sin dejar teclas «pegadas», sin abrir Inicio y pudiendo cambiar el foco. Windows negó `SetForegroundWindow` al motor cuando la orden venía del hook.

## Alternativas evaluadas

- **Seguir los modificadores desde el hook:** se pierde el momento de soltar una tecla si ocurre en la pantalla de bloqueo, y SUPER quedaría pulsada.
- **`AttachThreadInput` para tomar el foco:** une el motor a una aplicación que puede estar colgada.
- **Simular Alt para tomar el foco:** abre menús en algunas aplicaciones.
- **Tecla neutra registrada como atajo oficial:** Windows concede el foco a quien recibe un atajo suyo.

## Decisión

1. Los atajos vienen **apagados**, como el tiling. Se activan con `rheoctl keys on` o en la configuración.
2. Los modificadores se preguntan a Windows en el momento; solo se recuerda qué teclas interceptadas siguen pulsadas.
3. Al interceptar un atajo, Rheo inserta una tecla neutra (código 0xE8) registrada con `RegisterHotKey`. Evita que se abra Inicio y otorga el derecho a cambiar el foco. Si no se pudo registrar, el atajo funciona igual, sin esa garantía.
4. La Alt derecha nunca participa: es AltGr y escribe caracteres.
5. Ctrl+Alt+Win+P pausa y reanuda por `RegisterHotKey`, en otro hilo, y retira el hook sin esperar al motor.
6. El hook se reinstala al cambiar los monitores o reanudar el equipo, y como mucho cada 60 s al cambiar de ventana, porque Windows puede retirarlo en silencio.
7. Las acciones son los mismos comandos que `rheoctl`, más `run` y `browser`, que no se aceptan por el pipe.

## Justificación

Comprobado con pulsaciones reales: el foco cambia con el equipo en uso, Inicio no se abre, y pausar, parar o matar el motor devuelve el teclado.

## Consecuencias

`SUPER+F` maximiza; la pantalla completa real depende de cada aplicación. Con los atajos activos, SUPER+flechas deja de acoplar ventanas al modo de Windows aunque el tiling esté apagado. El registro no menciona los atajos pulsados.

## Riesgos

- Conceder el foco a quien recibe un atajo es comportamiento conocido de Windows, no un contrato documentado para este uso.
- Otro programa con hook propio puede quedarse antes con una tecla.
- Si una tecla interceptada se suelta en la pantalla de bloqueo, su siguiente pulsación se pierde.

## Decisiones relacionadas

[0006](0006-reversibilidad.md), [0008](0008-motor-de-teclado.md), [0010](0010-estrategia-de-recuperacion.md)

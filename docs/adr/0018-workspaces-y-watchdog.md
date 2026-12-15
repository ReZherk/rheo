# ADR 0018: Reglas de los workspaces y proceso vigilante

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

El [ADR 0009](0009-estrategia-de-workspaces.md) decide ocultar ventanas con `SW_HIDE`. Una ventana oculta no sale en la barra de tareas ni en Alt+Tab: si Rheo muere, el usuario no tiene forma de recuperarla.

## Problema

Cómo garantizar que toda ventana oculta reaparece aunque el motor muera, y qué ocurre con varios monitores, ventanas que vuelven solas y reinicios.

## Alternativas evaluadas

- **Recuperar al volver a arrancar:** suficiente para posiciones, no para ventanas invisibles.
- **Vigilante en el mismo ejecutable:** `taskkill /IM rheo.exe` terminaría los dos.
- **Vigilante residente desde el arranque:** un proceso más para quien no use workspaces.
- **Un juego de workspaces por monitor:** obliga a recordar en qué monitor está cada número.

## Decisión

**Seguridad**

1. Antes de ocultar, en este orden: hay un vigilante en marcha y `windows.toml` contiene las ventanas. Si algo falla, no se oculta nada y la orden devuelve un error.
2. `rheo-watchdog.exe` arranca la primera vez que se oculta algo y duerme hasta que el motor termina. Entonces muestra las ventanas y las devuelve a su sitio. Si muere él, el motor lanza otro antes de volver a ocultar.
3. Se lanza a través de un proceso intermedio que termina enseguida, para que «Finalizar árbol de procesos» no lo alcance, y fuera del *job* de la terminal cuando Windows lo permite.
4. El pipe del motor es también el cerrojo del journal: el vigilante solo lo toca si lo posee.
5. Al mostrar una ventana que no está en ningún monitor, se acerca al más próximo.
6. Pausar, parar y el atajo de emergencia muestran todas.

**Comportamiento**

7. Nueve workspaces globales. Cada monitor muestra uno. Ir a uno visible lleva a su monitor; ir a uno oculto lo trae al monitor en uso, salvo que tenga monitor propio o ventanas en otro.
8. Al desconectar un monitor, lo que estaba a la vista sigue a la vista, en el workspace del monitor al que Windows lleve cada ventana.
9. Una ventana oculta que su aplicación vuelve a mostrar pasa al workspace en uso.
10. Las aplicaciones asignadas abren en su workspace y lo muestran. Los diálogos se quedan donde aparecen, y al enviar una ventana van con ella.
11. Entre ejecuciones se recuerda qué workspace muestra cada monitor y dónde está cada ventana. No los layouts elegidos sobre la marcha: taparían lo que diga la configuración.
12. Llevar una ventana flotante a otro monitor es una orden del usuario, como maximizar: no se deshace.

## Justificación

Dormir esperando a un proceso no gasta CPU, y arrancarlo solo cuando hay algo que proteger no cuesta nada a los demás. Los números globales permiten que SUPER+3 signifique siempre lo mismo.

## Consecuencias

El primer cambio de workspace incluye el arranque del vigilante. Hay un ejecutable más que distribuir, junto al motor. El journal guarda también ventanas ocultas.

## Riesgos

Quien termine a la vez el motor y el vigilante dejará ventanas ocultas hasta `rheoctl recover` o el siguiente arranque. Un motor **bloqueado** no activa el vigilante: `recover` muestra las ventanas e indica que hay que terminarlo. Si una aplicación oculta por sí misma una ventana que Rheo ya ocultaba, volverá a mostrarse. Las paletas de herramientas que Rheo ignora no se ocultan con su ventana principal.

## Decisiones relacionadas

[0006](0006-reversibilidad.md), [0009](0009-estrategia-de-workspaces.md), [0010](0010-estrategia-de-recuperacion.md), [0016](0016-colocacion-de-ventanas.md)

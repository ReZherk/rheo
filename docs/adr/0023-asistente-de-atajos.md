# ADR 0023: Asistente de atajos

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La especificación pide una guía contextual de atajos al mantener SUPER, con retardo configurable. Además, cambiar un atajo exigía editar el archivo y conocer su sintaxis.

## Problema

Cómo saber que SUPER se mantiene pulsada sin guardar lo que se teclea ni abrir el menú Inicio, y cómo elegir una tecla nueva sin que el hook la capture.

## Alternativas evaluadas

- **Medir el tiempo en el motor:** obligaría a enviarle las pulsaciones de SUPER.
- **Un sondeo de `GetAsyncKeyState`:** trabajo continuo para algo ocasional.
- **Capturar el atajo nuevo con el hook, pulsándolo entero:** el hook tendría que entregar a otro proceso lo que se teclea, y SUPER+L u otros reservados actuarían igualmente.
- **Que la ventana de ajustes guarde su propia copia de los atajos:** habría dos fuentes.

## Decisión

1. `Hold`, en `rheo-input`, solo recuerda si SUPER está libre, en espera, mostrando la guía o usada. Vive en el hilo del teclado con un temporizador que solo existe mientras SUPER está pulsada. Otra tecla que no sea un modificador cancela o cierra la guía; no se guarda cuál.
2. Con la guía a la vista se comprueba cada 250 ms que SUPER sigue pulsada, porque al bloquear el equipo no se ve soltarla.
3. Al mostrarla se envía la tecla neutra del [ADR 0017](0017-atajos-sin-estado-y-foco.md), para que soltar SUPER no abra Inicio, y desde entonces se ocultan a Windows las repeticiones de SUPER, pero nunca su liberación: una repetición posterior a la tecla neutra volvía a abrirlo. Un toque corto sigue abriéndolo.
4. Al motor le llega únicamente «mostrar» u «ocultar», y lo pasa a `rheo-ui` con dos señales.
5. La guía es una ventana que no toma el foco ni recibe el ratón. Omite lo que no haría nada en ese momento y reúne en una línea las flechas y los números.
6. En los ajustes, los modificadores se eligen con botones y la tecla se pulsa sola, en la propia ventana. El hook no participa.
7. Cambiar un atajo son una o dos peticiones `configure`: primero el nuevo y luego el antiguo, de modo que un fallo intermedio deja dos atajos y nunca ninguno.
8. Lo que dice cada atajo y el dibujo de la guía están en un crate nuevo, `rheo-shortcuts`, porque lo usan los ajustes y `rheo-ui`.

## Justificación

El hook sigue sin guardar ni entregar lo que se teclea, y el archivo sigue siendo la única fuente.

## Consecuencias

Mantener SUPER más tiempo que el retardo y soltarla ya no abre Inicio mientras los atajos están encendidos. `guide_ms = 0` lo devuelve.

## Riesgos

- La lista de lo que hace Windows con cada atajo es una ayuda escrita a mano, incompleta, y puede quedar anticuada.
- Los programas de administrador en primer plano impiden ver SUPER: ahí no hay guía.

## Decisiones relacionadas

[0008](0008-motor-de-teclado.md), [0017](0017-atajos-sin-estado-y-foco.md), [0021](0021-ajustes-y-temas.md)

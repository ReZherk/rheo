# ADR 0019: Recolocar mientras se arrastra

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Soltar una ventana sobre otra las intercambiaba. En `master-stack` el lado izquierdo tenía siempre una sola ventana, y nada se movía hasta soltar. El usuario lo señaló al probarlo.

## Problema

Pasar ventanas de un lado a otro y ver el resultado durante el arrastre, sin recibir avisos de movimiento de todo el escritorio.

## Alternativas evaluadas

- **Decidir solo al soltar:** sencillo, pero obliga a adivinar el resultado.
- **Escuchar `EVENT_OBJECT_LOCATIONCHANGE` siempre:** se dispara sin parar y despertaría al motor por nada.
- **Consultar la posición con un temporizador:** trabajo periódico aunque el ratón no se mueva.

## Decisión

1. `EVENT_OBJECT_LOCATIONCHANGE` se escucha solo entre `EVENT_SYSTEM_MOVESIZESTART` y `MOVESIZEEND`, solo en el proceso de esa ventana y con un aviso cada 30 ms como mucho.
2. Durante el arrastre se mueven las demás; la ventana en la mano no se toca hasta soltarla.
3. En `master-stack` cada ventana recuerda si está en el lado principal. Llevarla al otro lado la añade allí, encima o debajo según la mitad a la que apunte el ratón. Ningún lado queda vacío: si era la única del suyo, se intercambian.
4. En los demás layouts, que no tienen lados, se intercambian.
5. Mientras se sostiene, un cambio solo se aplica si el hueco resultante queda bajo el ratón.

## Justificación

El coste existe solo mientras el usuario arrastra. La regla 5 evita que dos repartos se alternen sin fin con el ratón quieto.

## Consecuencias

`move` con el teclado sigue las mismas reglas. El lado de cada ventana no se guarda al parar el motor.

## Riesgos

- Cancelar el arrastre con Esc no deshace el reparto ya hecho.
- Una aplicación lenta tarda en apartarse; no bloquea a las demás.

## Decisiones relacionadas

[0003](0003-arquitectura-orientada-a-eventos.md), [0016](0016-colocacion-de-ventanas.md)

# ADR 0016: Planificar, anotar y después mover

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La fase 2 empieza a mover ventanas de otras aplicaciones. Rheo puede morir en cualquier momento y cualquiera de esas aplicaciones puede estar bloqueada.

## Problema

Mover ventanas sin perder su posición original, sin bloquearse y sin pelear con el usuario.

## Alternativas evaluadas

- **Que el motor mueva directamente:** mezcla decisiones con efectos y no se puede probar sin Windows.
- **`DeferWindowPos`:** mueve todas a la vez, pero espera a cada aplicación y falla en bloque.
- **`SetWindowPos` con `SWP_ASYNCWINDOWPOS`:** publica la petición y sigue; no confirma el resultado.
- **Recolocar continuamente:** layout siempre exacto, pero contradice al usuario.

## Decisión

1. `Engine::plan` devuelve qué ventanas deben moverse; no mueve nada.
2. `Mover` anota en `windows.toml` la posición original de las nuevas y espera a que esté en disco. Si no puede, no mueve nada y apaga el tiling.
3. `place` publica la petición sin esperar, compensando los bordes invisibles medidos en cada ventana.
4. Una ventana que Windows no deja mover sale del layout y se vuelve a planificar.
5. `tiling off`, `pause`, `stop`, el siguiente arranque y `rheoctl recover` restauran lo anotado.

Una ventana solo se recoloca si cambia su hueco o le ocurre algo. El tiling viene **apagado**.

## Justificación

Cada paso se prueba por separado, y el orden garantiza que un cierre forzado siempre es reversible. Comprobado matando el motor con ventanas reales y con una aplicación colgada.

## Consecuencias

Las ventanas no se mueven en el mismo fotograma. Maximizar una ventana en mosaico se respeta hasta el siguiente cambio de layout. Identidad de una ventana: `HWND`, proceso y hora de inicio del proceso.

## Riesgos

- Una aplicación puede ignorar la petición o imponer un tamaño mínimo: habrá solape. *Actualizado el 2026-12-15:* Rheo pregunta antes el tamaño mínimo y lo respeta si cabe.
- *Corregido el 2026-12-15:* se creía inevitable que volver a maximizar una ventana la activara. Pasar antes por minimizada lo evita, a cambio de una animación breve.
- Que una ventana parezca estar en su sitio no basta para no moverla: puede tener un movimiento anterior en camino. Solo cuenta lo último que se pidió. Por lo mismo, los bordes invisibles se miden hasta obtener dos lecturas iguales y posibles.
- Cada ventana nueva cuesta una escritura en disco.

## Decisiones relacionadas

[0003](0003-arquitectura-orientada-a-eventos.md), [0006](0006-reversibilidad.md), [0010](0010-estrategia-de-recuperacion.md)

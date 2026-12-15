# ADR 0009: Workspaces propios ocultando ventanas

- **Estado:** Propuesta
- **Fecha:** 2026-12-15

## Contexto

Cada workspace debe mostrar solo sus ventanas, con cambio instantáneo y sin APIs privadas.

## Problema

No hay una API pública pensada para esto. Hay que elegir cómo ocultar ventanas ajenas sin perderlas si Rheo muere.

## Alternativas evaluadas

| Opción | Ventaja | Problema |
|---|---|---|
| Escritorios virtuales (`IVirtualDesktopManager`) | Integración nativa | No crea, enumera ni cambia escritorios |
| `DWMWA_CLOAK` | Instantáneo y limpio | **Denegado** en ventanas ajenas (comprobado: `E_ACCESSDENIED`) |
| Cloak por COM interno | Lo mismo, entre procesos | API privada |
| `ShowWindow(SW_HIDE)` | Instantáneo; sale de la barra de tareas | Si Rheo muere, la ventana queda inaccesible |
| Mover fuera de la pantalla | La ventana sigue viva y accesible | Sigue en Alt+Tab; delicado con varios monitores |
| Minimizar | Siempre recuperable | Animación y cambios de estado visibles |

## Decisión

Dirección preferida: workspaces gestionados por Rheo con `SW_HIDE`, precedido por el registro en disco del ADR 0006 y un watchdog que muestre las ventanas si el motor muere. Se confirmará al inicio de la fase 4 con un prototipo que lo compare con mover fuera de la pantalla.

## Justificación

Es lo más cercano a la experiencia deseada usando APIs públicas; el riesgo se traslada a la recuperación, que controlamos.

## Consecuencias

Rheo no se integrará con los escritorios virtuales de Windows: las ventanas de otros escritorios aparecen *cloaked* y se ignoran. Probablemente será la primera necesidad real de un segundo proceso.

## Riesgos

Ventanas perdidas para el usuario: es el peor fallo posible del producto. Sin prueba de cierre forzado superada, no se publica. Algunas aplicaciones pueden reaccionar mal a ser ocultadas.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0006](0006-reversibilidad.md)

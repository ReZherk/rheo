# Estado del proyecto

Actualizado: 2026-12-15. Se actualiza en cada cambio relevante.

**Fase actual:** 0 y 1 implementadas, con verificaciones manuales pendientes. **Siguiente: fase 2, Tiling Engine.**

## Implementado

- Workspace con cinco crates y dos ejecutables ([módulos](modules/README.md)).
- Motor: ciclo de vida, eventos, estado, enumeración y clasificación de ventanas, monitores, foco.
- Configuración, registro con rotación, IPC, CLI, diagnóstico, modo seguro y reparación.
- Documentación, 15 ADR, validación local y definición de CI.

**Rheo todavía no modifica ninguna ventana.** `pause` y `resume` cambian el modo, pero aún no hay acciones que suspender.

## Próximas tareas (fase 2, en este orden)

1. **Registro de posiciones de ventanas** en `rheo-recovery` ([ADR 0006](adr/0006-reversibilidad.md)): guardar posición y estado originales antes del primer cambio, y restaurarlos en `pause`, `stop`, arranque y `rheoctl recover`. Identidad: `HWND` + proceso + hora de inicio. Nada que mueva ventanas se integra antes.
2. Crate `rheo-layout`: geometría pura. Empezar por Master Stack, Columns, Rows, Grid y Monocle; después BSP. Pruebas por propiedades.
3. Ejecutor en `rheo-windows`: posicionar sin bloquearse con ventanas colgadas y compensar los bordes invisibles.
4. Integración: `Engine` devuelve las posiciones deseadas; conciliar con `resync` en vez de borrar.
5. Órdenes `rheoctl layout list|set`, foco direccional, flotantes y gaps.
6. Decidir cómo enterarse de cambios de posición ajenos ([eventos excluidos](architecture/event-system.md)).

Conviene que el tiling esté **desactivado hasta que se pida** mientras madura, para no reorganizar por sorpresa el escritorio de quien lo prueba.

## Decisiones pendientes

| Decisión | Quién | Cuándo |
|---|---|---|
| Licencia del proyecto | Creador | Antes de publicar |
| Publicar el repositorio en GitHub y activar CI | Creador | Cuando quiera |
| Workspaces: confirmar [ADR 0009](adr/0009-estrategia-de-workspaces.md) | Prototipo | Inicio de la fase 4 |
| Renderizado y proceso de la interfaz: [ADR 0012](adr/0012-renderizado-nativo.md) | Prototipo | Inicio de la fase 5 |

## Problemas conocidos

- Maximizar o mover una ventana por programa no actualiza el estado hasta el siguiente aviso; `rheoctl windows` sí es exacto.
- Un motor bloqueado, no caído, hay que terminarlo a mano.
- Las aplicaciones UWP no se distinguen entre sí por nombre de proceso.

## Validaciones

Realizadas el 2026-12-15 en Windows 11 Home 26200, dos monitores al 100 %:

- `scripts/check.ps1` completo: formato, Clippy sin avisos, 49 pruebas, documentación y dependencias.
- Motor en *release* sobre un escritorio real: 19 ventanas, clasificadas como se esperaba, y dos monitores con coordenadas negativas.
- [Rendimiento](PERFORMANCE.md) del motor medido.
- Sondas de atajos reservados y de *cloak* entre procesos ([resultados](WINDOWS_COMPATIBILITY.md)).

Pendientes:

- CI en GitHub Actions: definida, **nunca ejecutada** porque el repositorio no se ha publicado.
- Todas las [comprobaciones manuales](TESTING.md#solo-a-mano): monitores en caliente, suspensión, cierre de sesión, Ctrl+C, ventanas elevadas.
- Escalados distintos del 100 %, DPI mixto, ARM64 y otras versiones de Windows 11.
- Uso continuado durante horas o días.

## Bloqueos

Ninguno.

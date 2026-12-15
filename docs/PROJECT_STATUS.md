# Estado del proyecto

Actualizado: 2026-12-15. Se actualiza en cada cambio relevante.

**Fase actual:** 3, Keyboard. Implementada y probada con pulsaciones simuladas; falta usarla con un teclado físico. Fases 0 y 1 implementadas; de la 2 faltan los extras y usarla con aplicaciones reales.

## Implementado

- Workspace con siete crates y dos ejecutables ([módulos](modules/README.md)).
- Motor: ciclo de vida, eventos, estado, clasificación de ventanas, monitores, foco.
- **Tiling** en varios monitores, apagado de forma predeterminada: siete layouts, uno por monitor si se quiere, separación, tamaños ajustables por orden o con el ratón, tamaños mínimos, foco direccional, mover, flotar, pantalla completa respetada.
- **Reversión:** la posición original se anota antes de mover y se restaura siempre, también tras matar el motor.
- **Atajos** con la tecla Windows, configurables y apagados de forma predeterminada; el teclado vuelve al pausar, parar o matar el motor, y hay un atajo de emergencia independiente.
- Configuración, registro con rotación, IPC, CLI, diagnóstico, modo seguro y reparación.
- Documentación, 17 ADR, validación local y definición de CI.

Aún no hay workspaces ni interfaz gráfica. Los atajos de la especificación para workspaces y paleta de comandos llegarán con ellos.

## Próximas tareas

1. **Probar tiling y atajos con aplicaciones y teclado reales** ([lista](TESTING.md#solo-a-mano)) y corregir lo que aparezca. Es lo más valioso ahora.
2. Fase 4, workspaces: prototipo según el [ADR 0009](adr/0009-estrategia-de-workspaces.md).
3. Extras pendientes de la fase 2:
   - Reglas por aplicación para flotar o elegir monitor; ventanas siempre visibles.
   - Bordes de la ventana enfocada, si DWM los permite entre procesos.
   - Scrolling, layouts personalizados y animaciones opcionales.

## Decisiones pendientes

| Decisión | Quién | Cuándo |
|---|---|---|
| Licencia del proyecto | Creador | Antes de publicar |
| Publicar el repositorio en GitHub y activar CI | Creador | Cuando quiera |
| Workspaces: confirmar [ADR 0009](adr/0009-estrategia-de-workspaces.md) | Prototipo | Inicio de la fase 4 |
| Renderizado y proceso de la interfaz: [ADR 0012](adr/0012-renderizado-nativo.md) | Prototipo | Inicio de la fase 5 |

## Problemas conocidos

- Maximizar, mover por programa o salir de pantalla completa no actualiza el estado hasta el siguiente aviso; `rheoctl windows` sí es exacto.
- Si los tamaños mínimos de todas las ventanas no caben en el monitor, se solapan.
- Los layouts y tamaños elegidos con la CLI o el ratón se pierden al parar el motor.
- Un motor bloqueado, no caído, hay que terminarlo a mano.
- Las aplicaciones UWP no se distinguen entre sí por nombre de proceso.

## Validaciones

Realizadas el 2026-12-15 en Windows 11 Home 26200, dos monitores al 100 %:

- `scripts/check.ps1` completo: formato, Clippy sin avisos, 121 pruebas (más 5 bajo demanda, que toman el foco o pulsan la tecla Windows), documentación y dependencias.
- Tiling con ventanas reales de otro proceso: activar, pausar, parar, **matar el motor**, aplicación colgada, abrir, cerrar, minimizar, maximizar, mover, flotar, foco, tamaño mínimo, arrastrar, pantalla completa y ventanas con más privilegios. Sin fallos en 30 repeticiones del conjunto y 300 de la prueba que fallaba a veces, tras corregir dos carreras que dejaban ventanas con un tamaño equivocado.
- Atajos con pulsaciones simuladas: solo se oculta lo configurado, Inicio no se abre, el foco cambia con el equipo en uso, y pausar, parar o matar el motor devuelve el teclado.
- Motor en *release* sobre un escritorio real: 19 ventanas, clasificadas como se esperaba, y dos monitores con coordenadas negativas.
- [Rendimiento](PERFORMANCE.md) del motor medido.
- Sondas de atajos reservados y de *cloak* entre procesos ([resultados](WINDOWS_COMPATIBILITY.md)).

Pendientes:

- **Tiling con aplicaciones reales:** no se ha activado sobre el escritorio del usuario.
- Ventanas elevadas reales y juegos reales: solo se han probado equivalentes simulados.
- **Atajos con un teclado físico**, incluidos AltGr, Win+L y una ventana elevada enfocada.
- Que el hook se recupere tras retirarlo Windows: la reinstalación periódica no se ha visto actuar en un caso real.
- Arrastrar con el ratón de verdad: las pruebas generan el aviso que Windows emite al soltar.
- CI en GitHub Actions: definida, **nunca ejecutada** porque el repositorio no se ha publicado.
- Todas las [comprobaciones manuales](TESTING.md#solo-a-mano): monitores en caliente, suspensión, cierre de sesión, Ctrl+C.
- Escalados distintos del 100 %, DPI mixto, ARM64 y otras versiones de Windows 11.
- Uso continuado durante horas o días.

## Bloqueos

Ninguno.

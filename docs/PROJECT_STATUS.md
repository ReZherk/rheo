# Estado del proyecto

Actualizado: 2026-12-15. Se actualiza en cada cambio relevante.

**Fase actual:** 2, Tiling Engine. Núcleo terminado y probado con ventanas de prueba; falta usarlo con aplicaciones reales y completar los extras. Fases 0 y 1 implementadas.

## Implementado

- Workspace con seis crates y dos ejecutables ([módulos](modules/README.md)).
- Motor: ciclo de vida, eventos, estado, clasificación de ventanas, monitores, foco.
- **Tiling** en varios monitores, apagado de forma predeterminada: siete layouts, uno por monitor si se quiere, separación, tamaños ajustables por orden o con el ratón, tamaños mínimos, foco direccional, mover, flotar, pantalla completa respetada.
- **Reversión:** la posición original se anota antes de mover y se restaura siempre, también tras matar el motor.
- Configuración, registro con rotación, IPC, CLI, diagnóstico, modo seguro y reparación.
- Documentación, 16 ADR, validación local y definición de CI.

Todo se maneja con `rheoctl`: aún no hay atajos, workspaces ni interfaz gráfica.

## Próximas tareas

1. **Probar el tiling con aplicaciones reales** ([lista](TESTING.md#solo-a-mano)) y corregir lo que aparezca. Es lo más valioso ahora.
2. Fase 3, teclado: prototipo del hook según el [ADR 0008](adr/0008-motor-de-teclado.md). Sin atajos, el tiling no es cómodo a diario, así que conviene adelantarla a los extras.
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

- `scripts/check.ps1` completo: formato, Clippy sin avisos, 102 pruebas (más dos bajo demanda, que toman el foco), documentación y dependencias.
- Tiling con ventanas reales de otro proceso: activar, pausar, parar, **matar el motor**, aplicación colgada, abrir, cerrar, minimizar, maximizar, mover, flotar, foco, tamaño mínimo, arrastrar, pantalla completa y ventanas con más privilegios. Sin fallos en 40 repeticiones, tras corregir una carrera que dejaba ventanas con un tamaño equivocado.
- Motor en *release* sobre un escritorio real: 19 ventanas, clasificadas como se esperaba, y dos monitores con coordenadas negativas.
- [Rendimiento](PERFORMANCE.md) del motor medido.
- Sondas de atajos reservados y de *cloak* entre procesos ([resultados](WINDOWS_COMPATIBILITY.md)).

Pendientes:

- **Tiling con aplicaciones reales:** no se ha activado sobre el escritorio del usuario.
- Ventanas elevadas reales y juegos reales: solo se han probado equivalentes simulados.
- Las dos pruebas que toman el foco pasaron una vez con esta versión, antes del último cambio en el motor; después Windows no cedió el foco porque el equipo estaba en uso. Repetirlas con el equipo libre.
- Arrastrar con el ratón de verdad: las pruebas generan el aviso que Windows emite al soltar.
- CI en GitHub Actions: definida, **nunca ejecutada** porque el repositorio no se ha publicado.
- Todas las [comprobaciones manuales](TESTING.md#solo-a-mano): monitores en caliente, suspensión, cierre de sesión, Ctrl+C.
- Escalados distintos del 100 %, DPI mixto, ARM64 y otras versiones de Windows 11.
- Uso continuado durante horas o días.

## Bloqueos

Ninguno.

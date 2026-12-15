# Estado del proyecto

Actualizado: 2026-12-15. Se actualiza en cada cambio relevante.

**Fase actual:** 4, Workspaces. Implementada y probada con ventanas de prueba; falta usarla con aplicaciones reales y desconectar un monitor de verdad. Fases 0, 1 y 3 implementadas, la 3 sin probar con un teclado físico; de la 2 faltan los extras y usarla con aplicaciones reales.

## Implementado

- Workspace con siete crates y tres ejecutables ([módulos](modules/README.md)).
- Motor: ciclo de vida, eventos, estado, clasificación de ventanas, monitores, foco.
- **Tiling** en varios monitores, apagado de forma predeterminada: siete layouts, uno por monitor si se quiere, separación, tamaños ajustables por orden o con el ratón, tamaños mínimos, foco direccional, mover, flotar, pantalla completa respetada.
- **Reversión:** la posición original se anota antes de mover y se restaura siempre, también tras matar el motor.
- **Atajos** con la tecla Windows, configurables y apagados de forma predeterminada; el teclado vuelve al pausar, parar o matar el motor, y hay un atajo de emergencia independiente.
- **Workspaces:** nueve, en varios monitores, con o sin tiling; enviar ventanas con sus diálogos, nombre, layout, monitor y aplicaciones propias, y memoria entre ejecuciones.
- **Vigilante:** si el motor muere, las ventanas ocultas reaparecen y vuelven a su sitio.
- Configuración, registro con rotación, IPC, CLI, diagnóstico, modo seguro y reparación.
- Documentación, 19 ADR, validación local y definición de CI.

Aún no hay interfaz gráfica. De los workspaces de la especificación faltan el icono, el cambio con el ratón y la previsualización, que necesitan la barra (fase 5), y el fondo y el perfil (fase 7).

## Próximas tareas

1. **Probar tiling, atajos y workspaces con aplicaciones y teclado reales** ([lista](TESTING.md#solo-a-mano)) y corregir lo que aparezca. Es lo más valioso ahora.
2. Fase 5, Rheo Bar: prototipo según los [ADR 0012](adr/0012-renderizado-nativo.md) y [0013](adr/0013-barra-superior.md).
3. Extras pendientes de la fase 2:
   - Reglas por aplicación para flotar o elegir monitor; ventanas siempre visibles.
   - Bordes de la ventana enfocada, si DWM los permite entre procesos.
   - Scrolling, layouts personalizados y animaciones opcionales.

## Decisiones pendientes

| Decisión | Quién | Cuándo |
|---|---|---|
| Licencia del proyecto | Creador | Antes de publicar |
| Publicar el repositorio en GitHub y activar CI | Creador | Cuando quiera |
| Renderizado y proceso de la interfaz: [ADR 0012](adr/0012-renderizado-nativo.md) | Prototipo | Inicio de la fase 5 |

## Problemas conocidos

- Maximizar, mover por programa o salir de pantalla completa no actualiza el estado hasta el siguiente aviso; `rheoctl windows` sí es exacto.
- Los layouts y tamaños elegidos con la CLI o el ratón se pierden al parar el motor.
- Un motor bloqueado, no caído, hay que terminarlo a mano; `rheoctl recover` muestra antes las ventanas ocultas.
- Las paletas de herramientas que Rheo ignora siguen a la vista al ocultar su ventana principal.
- Una aplicación que se oculte a sí misma (a la bandeja, por ejemplo) mientras Rheo ya la ocultaba reaparecerá al volver a su workspace.
- Las aplicaciones UWP no se distinguen entre sí por nombre de proceso.
- Cancelar un arrastre con Esc no deshace el reparto hecho mientras duraba.

## Validaciones

Realizadas el 2026-12-15 en Windows 11 Home 26200, dos monitores al 100 %:

- `scripts/check.ps1` completo: formato, Clippy sin avisos, 165 pruebas (más 8 bajo demanda, que toman el foco o pulsan la tecla Windows), documentación y dependencias.
- Tiling con ventanas reales de otro proceso: activar, pausar, parar, **matar el motor**, aplicación colgada, abrir, cerrar, minimizar, maximizar, mover, flotar, foco, tamaño mínimo, arrastrar, pantalla completa y ventanas con más privilegios. Sin fallos en 30 repeticiones del conjunto y 300 de la prueba que fallaba a veces, tras corregir dos carreras que dejaban ventanas con un tamaño equivocado.
- Workspaces con ventanas reales de otro proceso: cambiar, enviar, pausar, parar, **matar el motor y su árbol de procesos**, arrancar otro en el acto, falta del vigilante, aplicación colgada, ventana fuera de los monitores, minimizada, maximizada y con más privilegios, y envío entre los dos monitores. Las pruebas del motor, 40 repeticiones sin fallos.
- Atajos con pulsaciones simuladas: solo se oculta lo configurado, Inicio no se abre, el foco cambia con el equipo en uso, y pausar, parar o matar el motor devuelve el teclado.
- Motor en *release* sobre un escritorio real: 19 ventanas, clasificadas como se esperaba, y dos monitores con coordenadas negativas.
- [Rendimiento](PERFORMANCE.md) del motor medido.
- Sondas de atajos reservados y de *cloak* entre procesos ([resultados](WINDOWS_COMPATIBILITY.md)).

Pendientes:

- **Tiling con más aplicaciones reales:** el usuario lo activó con Edge, ChatGPT, dos Exploradores y Orca. Apareció un solape porque no cabían en una columna; corregido, y el usuario confirmó que ya se ve bien. Señaló también que arrastrar al lado izquierdo no añadía la ventana; corregido, pendiente de que lo repita.
- Ventanas elevadas reales y juegos reales: solo se han probado equivalentes simulados.
- **Atajos con un teclado físico**, incluidos AltGr, Win+L y una ventana elevada enfocada.
- Que el hook se recupere tras retirarlo Windows: la reinstalación periódica no se ha visto actuar en un caso real.
- **Desconectar un monitor de verdad:** probado solo con una plataforma simulada.
- **Workspaces con aplicaciones reales**, sobre todo UWP, Office y las de la bandeja.
- Arrastrar con el ratón de verdad: las pruebas mueven la ventana y generan los avisos que Windows emite al agarrar y soltar, sin ratón.
- CI en GitHub Actions: definida, **nunca ejecutada** porque el repositorio no se ha publicado.
- Todas las [comprobaciones manuales](TESTING.md#solo-a-mano): monitores en caliente, suspensión, cierre de sesión, Ctrl+C.
- Escalados distintos del 100 %, DPI mixto, ARM64 y otras versiones de Windows 11.
- Uso continuado durante horas o días.

## Bloqueos

Ninguno.

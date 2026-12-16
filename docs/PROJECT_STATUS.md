# Estado del proyecto

Actualizado: 2026-12-15. Se actualiza en cada cambio relevante.

**Fase actual:** la 10. Hechos la revisión completa del código y sus correcciones, la guía corta y la publicación en GitHub con licencia MIT. El usuario lo instaló el 2026-12-15 y, al reiniciar, Rheo se abrió solo. Faltan la actualización a 0.1.1 y 7 días de uso real sin fallos. De la 8 está hecho el dock, que el usuario ha probado; ocultar la barra de tareas queda pendiente de que lo pida. La 7 se cerró con temas, ventana de ajustes, centro de control y asistente de atajos; el resto está [aplazado](../ROADMAP.md). Fases 0, 1, 3, 4, 5 y 6 implementadas; de la 2 faltan los extras. El usuario usa el tiling, los atajos, los workspaces y el lanzador en su escritorio.

## Implementado

- Workspace con catorce crates y cinco ejecutables ([módulos](modules/README.md)).
- Motor: ciclo de vida, eventos, estado, clasificación de ventanas, monitores, foco.
- **Tiling** en varios monitores, apagado de forma predeterminada: siete layouts, uno por monitor si se quiere, separación, tamaños ajustables por orden o con el ratón, tamaños mínimos, foco direccional, mover, flotar, pantalla completa respetada.
- **Reversión:** la posición original se anota antes de mover y se restaura siempre, también tras matar el motor.
- **Atajos** con la tecla Windows, configurables y apagados de forma predeterminada; el teclado vuelve al pausar, parar o matar el motor, y hay un atajo de emergencia independiente.
- **Workspaces:** nueve, en varios monitores, con o sin tiling; enviar ventanas con sus diálogos, nombre, layout, monitor y aplicaciones propias, y memoria entre ejecuciones.
- **Vigilante:** si el motor muere, las ventanas ocultas reaparecen y vuelven a su sitio.
- **Barra**, apagada de forma predeterminada: una por monitor, con menú de Rheo, aplicación en uso, workspaces, tiling, layout, atajos, multimedia, red, Bluetooth, volumen, batería, rendimiento, fecha y hora, en el orden que se elija. Paneles desplegables ([lista](modules/rheo-bar.md)). Ratón, teclado y lectores de pantalla; modo claro, oscuro y contraste alto. Español o inglés, según Windows.
- **Lanzador** (SUPER+Espacio o `rheoctl launcher`): aplicaciones, archivos, ajustes de Windows y acciones de Rheo en una lista con iconos, tolerante a acentos, iniciales y erratas; lo más usado, primero. Calcula y ejecuta órdenes.
- **Ajustes** (`rheoctl settings`, la barra o el lanzador): ventana propia que cambia `config.toml` sin perder los comentarios; `rheoctl config set|reset` hace lo mismo. Temas como Windows, oscuro, claro y negro puro, y color de énfasis.
- **Centro de control** (SUPER+A, la barra, `rheoctl control` o el lanzador): volumen general y por aplicación, brillo del portátil, red, Bluetooth, multimedia, tema y estado de Rheo ([ADR 0022](adr/0022-centro-de-control.md)).
- **Asistente de atajos:** guía al mantener SUPER y página de los ajustes para verlos y cambiarlos, con aviso de conflictos ([ADR 0023](adr/0023-asistente-de-atajos.md)).
- **Dock**, apagado de forma predeterminada: programas fijos y abiertos en el monitor principal, con su menú ([ADR 0024](adr/0024-dock.md)). No toca la barra de tareas.
- **Aviso de ventanas fuera de alcance:** la barra y `rheoctl status` dicen qué programas de administrador no se pueden ordenar, y Rheo deja de intentarlo.
- Configuración, registro con rotación, IPC, CLI, diagnóstico, modo seguro y reparación.
- **Instalador** por usuario, actualización con vuelta atrás, desinstalador e inicio con Windows opcional ([ADR 0025](adr/0025-instalador-propio.md)).
- Documentación, 25 ADR, validación local y definición de CI.

De los workspaces de la especificación faltan el fondo y el perfil (aplazados). De la barra, los menús propios de cada aplicación y las automatizaciones; las notificaciones las muestra Windows ([motivo](adr/0020-estado-del-equipo-y-paneles.md)).

## Próximas tareas

1. **Probar tiling, atajos y workspaces con aplicaciones y teclado reales** ([lista](TESTING.md#solo-a-mano)) y corregir lo que aparezca. Es lo más valioso ahora.
2. Dock: preguntar al usuario antes de ocultar la barra de tareas con el ocultado automático oficial, que debe volver siempre. Está por decidir si los iconos crecen al pasar el ratón.
3. Que el usuario actualice con `dist\Rheo-Setup-0.1.1.exe` (`scripts/package.ps1`) y lo use 7 días. CI aún no ha terminado en verde: falló una prueba de `crates/rheo-windows/tests/desktop.rs` cuya ventana no cabía en su pantalla; corregida, por confirmar allí. Cada instalador que se entregue sube la versión, para que se distinga.
4. Extras pendientes de la fase 2:
   - Reglas por aplicación para flotar o elegir monitor; ventanas siempre visibles.
   - Bordes de la ventana enfocada, si DWM los permite entre procesos.
   - Scrolling, layouts personalizados y animaciones opcionales.

## Decisiones pendientes

| Decisión | Quién | Cuándo |
|---|---|---|
| Publicar instaladores para descargar, con los avisos de licencia de las bibliotecas | Creador | Cuando quiera |

## Problemas conocidos

- Si un programa multimedia no contesta nunca a Windows, la barra deja de actualizar también volumen, red y Bluetooth. Visto al leer el código, nunca en la práctica.
- Otro usuario con sesión abierta en el mismo equipo podría ocupar antes el nombre del pipe: Rheo diría que ya está en marcha.
- Al pasar una ventana a un monitor con otra escala, sus bordes se calculan con la anterior: puede quedar un hueco de unos píxeles.
- Maximizar, mover por programa o salir de pantalla completa no actualiza el estado hasta el siguiente aviso; `rheoctl windows` sí es exacto.
- Los layouts y tamaños elegidos con la CLI o el ratón se pierden al parar el motor.
- Un motor bloqueado, no caído, hay que terminarlo a mano; `rheoctl recover` muestra antes las ventanas ocultas.
- Las paletas de herramientas que Rheo ignora siguen a la vista al ocultar su ventana principal.
- Una aplicación que se oculte a sí misma (a la bandeja, por ejemplo) mientras Rheo ya la ocultaba reaparecerá al volver a su workspace.
- Las aplicaciones UWP no se distinguen entre sí por nombre de proceso.
- Cancelar un arrastre con Esc no deshace el reparto hecho mientras duraba.

## Validaciones

Realizadas el 2026-12-15 en Windows 11 Home 26200, dos monitores al 100 %:

- `scripts/check.ps1` completo: formato, Clippy sin avisos, 235 pruebas (más 16 bajo demanda, que toman el foco o pulsan la tecla Windows), documentación y dependencias, en `30e4a32`. Con el centro de control (`423c0d1`), lo mismo, con las de barra (5) y teclado (4) en el escritorio real. Con el asistente de atajos, lo mismo salvo esas nueve (ver pendientes).
- Tiling con ventanas reales de otro proceso: activar, pausar, parar, **matar el motor**, aplicación colgada, abrir, cerrar, minimizar, maximizar, mover, flotar, foco, tamaño mínimo, arrastrar, pantalla completa y ventanas con más privilegios. Sin fallos en 30 repeticiones del conjunto y 300 de la prueba que fallaba a veces, tras corregir dos carreras que dejaban ventanas con un tamaño equivocado.
- Workspaces con ventanas reales de otro proceso: cambiar, enviar, pausar, parar, **matar el motor y su árbol de procesos**, arrancar otro en el acto, falta del vigilante, aplicación colgada, ventana fuera de los monitores, minimizada, maximizada y con más privilegios, y envío entre los dos monitores. Las pruebas del motor, 40 repeticiones sin fallos.
- Barra en los dos monitores: reservar y devolver el espacio, cerrar, reabrir, matar la barra, **matar el motor**, clic, UI Automation, teclado y pantalla completa con una ventana de prueba. 8 repeticiones sin fallos.
- Paneles con ventanas de prueba: abrir y cerrar con cada botón del ratón, elegir un layout, teclado y devolver el foco. Los cinco que abren los módulos se han visto en pantalla. El volumen, Bluetooth y la multimedia del usuario **solo se han leído, nunca cambiado**.
- Lanzador con ventanas de prueba: abrir y cerrar con el atajo, devolver el foco, actuar sobre la ventana de antes, teclado, clic, UI Automation, motivo de un rechazo, y reabrir tras matar su proceso. 10 repeticiones sin fallos.
- Atajos con pulsaciones simuladas: solo se oculta lo configurado, Inicio no se abre, el foco cambia con el equipo en uso, y pausar, parar o matar el motor devuelve el teclado.
- Motor en *release* sobre un escritorio real: 19 ventanas, clasificadas como se esperaba, y dos monitores con coordenadas negativas.
- Ajustes, centro de control y guía de atajos en un escritorio aparte: abrir, cambiar de página, guardar, cambiar un atajo y verlo en la guía, reflejar un cambio hecho desde fuera y cerrar con Escape.
- En CI, sobre un escritorio real de GitHub (`0e06428`, 2026-12-16): las pruebas de barra (5), dock (3, con la de reservar su espacio) y teclado (4) que no son bajo demanda.
- Instalador real en carpetas y registro aislados: instalar, actualizar en marcha, versión que no arranca, instalador dañado y desinstalar. Sus ventanas, vistas en un escritorio aparte.
- Dock en un escritorio aparte, con ventanas de prueba: ir a una de otro workspace, minimizar, restaurar, fijar, quitar, menú y cerrar; visto en claro y oscuro, con el nombre encima. También con todas las demás pruebas que no necesitan el escritorio real.
- [Rendimiento](PERFORMANCE.md) del motor, los ajustes y el dock medido.
- Sondas de atajos reservados y de *cloak* entre procesos ([resultados](WINDOWS_COMPATIBILITY.md)).

Pendientes:

- **Instalador en el sitio real:** el usuario instaló y todo quedó en su sitio. Tras reiniciar, Rheo arrancó solo 45 s después del escritorio, y el apagado de Windows lo cerró limpiamente. Falta actualizar y desinstalar de verdad, SmartScreen y otros antivirus.
- **Correcciones de la revisión:** con pruebas las del motor, el pipe, el registro de ventanas, la configuración, los ajustes y el instalador. Sin prueba automática: escalas distintas, pantalla completa, Alt+F4, Shift+F10, lector de pantalla real y contraste alto.
- **Tiling con más aplicaciones reales:** el usuario lo activó con Edge, ChatGPT, dos Exploradores y Orca. Apareció un solape porque no cabían en una columna; corregido, y el usuario confirmó que ya se ve bien. Señaló también que arrastrar al lado izquierdo no añadía la ventana; corregido, y lo dio por bueno.
- Juegos reales: solo se han probado equivalentes simulados. Con una ventana elevada real (el Administrador de tareas del usuario) Rheo la deja fuera y sigue con las demás.
- **Asistente de atajos:** el usuario confirmó con su teclado que la guía aparece al mantener SUPER, se va al soltarla o al usar un atajo, e Inicio solo se abre con un toque corto. Falta bloquear el equipo con la guía a la vista, ejecutar la prueba automática que pulsa la tecla Windows y repetir las de barra (5) y teclado (4), porque el cambio toca el hook.
- **Dock en el escritorio real:** reservar su espacio encima de la barra de tareas (hay una prueba, sin ejecutar: `windows_make_room_for_the_dock_and_take_it_back`), abrir programas, foco, aplicaciones de la Store y web, ventanas de administrador, teclado, contraste alto, transparencia y otras escalas. Las cinco pruebas de la barra tampoco se han repetido, y el dock cambia cómo se abren y cierran las barras.
- **Ajustes y temas:** la ventana se ha probado y visto en un escritorio aparte, sin ratón ni foco reales; falta en el escritorio normal, al pasar de un monitor a otro con distinta escala, y la barra y el lanzador con los temas nuevos.
- **Centro de control:** probado y visto en un escritorio aparte, sin barra. Falta con la barra, SUPER+A, y cambiar de verdad el brillo y el volumen de una aplicación: las pruebas no tocan los del usuario.
- **Atajos con un teclado físico**, incluidos AltGr, Win+L y una ventana elevada enfocada.
- Que el hook se recupere tras retirarlo Windows: la reinstalación periódica no se ha visto actuar en un caso real.
- **Desconectar un monitor de verdad:** probado solo con una plataforma simulada.
- **Abrir una aplicación desde el lanzador**, clásica y de la Store, y que quede delante. Solo se ha comprobado que Windows reconoce los destinos.
- **Órdenes al equipo:** cambiar el volumen, silenciar, apagar y encender Bluetooth, y pausar o saltar canciones; red por Wi-Fi; y que la fecha abra las notificaciones ([lista](TESTING.md#solo-a-mano)).
- **Lanzador:** abrir archivos, páginas de Configuración y órdenes; copiar un resultado; Narrador, tildes y métodos de entrada, modo claro, contraste alto y escalas distintas del 100 %.
- **Barra:** Narrador, contraste alto, modo claro, texto ampliado, reinicio de Explorer y escalas distintas. La accesibilidad se ha comprobado con un cliente de UI Automation propio, no con un lector de pantalla.
- **Workspaces con aplicaciones reales**, sobre todo UWP, Office y las de la bandeja.
- Arrastrar con el ratón de verdad: las pruebas mueven la ventana y generan los avisos que Windows emite al agarrar y soltar, sin ratón.
- CI en GitHub Actions: definida, **nunca ejecutada** porque el repositorio no se ha publicado.
- Todas las [comprobaciones manuales](TESTING.md#solo-a-mano): monitores en caliente, suspensión y cierre de sesión.
- Escalados distintos del 100 %, DPI mixto, ARM64 y otras versiones de Windows 11.
- Uso continuado durante horas o días.

## Bloqueos

Ninguno.

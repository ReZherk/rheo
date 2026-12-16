# Roadmap

Cada fase termina cuando se cumplen sus criterios y la definición de terminado de [AGENTS.md](AGENTS.md). El avance real está en [docs/PROJECT_STATUS.md](docs/PROJECT_STATUS.md); los requisitos completos, en [docs/SPECIFICATION.md](docs/SPECIFICATION.md).

| Fase | Contenido | Criterios de aceptación |
|---|---|---|
| **0 · Foundation** | Investigación, arquitectura, documentación, ADR, CI | `scripts/check.ps1` en verde; un agente nuevo puede continuar solo con el repositorio |
| **1 · Native Core** | Ciclo de vida, eventos, estado, ventanas, monitores, configuración, diagnóstico, recuperación mínima | Detecta abrir, cerrar y enfocar sin polling; CPU en reposo ≈ 0 %; una configuración rota no impide arrancar; tres caídas activan el modo seguro |
| **2 · Tiling** | Master Stack, BSP, Columns, Rows, Grid, Monocle, Floating; navegación, foco, reglas, gaps | Layouts puros con pruebas de propiedades (sin solapes ni huecos); cálculo < 16 ms con 100 ventanas; `pause`, `stop` y `recover` devuelven cada ventana a su posición original, también tras matar el proceso; una ventana colgada no bloquea el motor |
| **3 · Keyboard** | Tecla SUPER, atajos configurables, pausa | Ningún atajo de Rheo activo en pausa; matar el motor devuelve el teclado al instante; callback medido muy por debajo del límite de Windows; ninguna pulsación en disco |
| **4 · Workspaces** | Espacios, mover ventanas, multimonitor, reglas, persistencia | Ninguna ventana queda inaccesible tras matar el motor; desconectar un monitor no pierde ventanas |
| **5 · Rheo Bar** | Barra nativa, workspaces, módulos, selector de layouts | Reserva y libera su espacio correctamente; navegable por teclado y lector de pantalla; entorno residente < 80 MB |
| **6 · Rheo Launch** | Paleta de comandos, búsqueda, comandos internos | Visible en < 100 ms; utilizable sin ratón |
| **7 · Desktop Experience** | Centro de control, temas, ajustes gráficos, asistente de atajos | Ajustes gráficos y TOML comparten una única fuente; cada limitación se comunica en la interfaz |
| **8 · Immersive Mode** | Dock de aplicaciones ([ADR 0024](docs/adr/0024-dock.md)); después, ocultar la barra de tareas y recuperación avanzada | El dock no consume CPU en reposo; la barra de tareas vuelve siempre, también tras matar Rheo; evaluación documentada del reemplazo de Explorer |
| **9 · Distribution** | Instalador, inicio automático y desinstalador ([ADR 0025](docs/adr/0025-instalador-propio.md)). Las actualizaciones por internet esperan a que se publique Rheo, y las migraciones, a que haya otra versión de la configuración | Desinstalar no deja rastro salvo, si se elige, la configuración; una actualización fallida vuelve a la versión anterior |
| **10 · Release** | Optimización, auditorías, accesibilidad, estabilidad, documentación de usuario | Objetivos de [PERFORMANCE.md](docs/PERFORMANCE.md) medidos; 7 días de uso continuo sin fallos |

Scrolling Tiling y los layouts personalizados se abordan al final de la fase 2, cuando la interfaz de layouts esté asentada.

**Aplazado por decisión del creador (2026-12-15), sin fecha:** perfiles, sesiones, el resto de los temas (tipografía, esquinas, transparencia, desenfoque, animaciones y fondos) y editar workspaces o añadir atajos de programas desde los ajustes. La fase 7 se da por cerrada sin ello.

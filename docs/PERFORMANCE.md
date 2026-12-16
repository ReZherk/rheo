# Rendimiento

## Objetivos

Aspiraciones, no garantías.

| Métrica | Objetivo | Medido (2026-12-15) |
|---|---|---|
| Memoria del motor | < 20 MB | 1,6 MB privada · 10 MB working set |
| Memoria del entorno residente completo | < 80 MB | Motor y barra con sus módulos, 14 MB privada; 22 MB después de abrir el lanzador, que conserva aplicaciones, archivos e iconos |
| Memoria de la barra | Dentro de los 80 MB | 12,3 MB privada con dos monitores y los módulos predeterminados. Sin ellos era estable tras 360 cambios de workspace |
| CPU en reposo | ≈ 0 % | Entre 0 y 16 ms de CPU en 60 s (0,03 %), el límite de la medida |
| Mostrar la barra | Sin objetivo | Dibujada unos 75 ms después de arrancar su proceso (4 arranques); desde `rheoctl`, entre 120 y 140 ms en los arranques que se pudieron observar. Reservar el espacio, de 1 a 2,2 s: lo que tarda Windows en recolocar el escritorio. Durante ese tiempo, otros programas pueden quedarse parados unos 0,6 s al consultar ventanas (1,7 s la primera vez) |
| CPU de la barra | ≈ 0 % | 31 ms en 60 s con el equipo en uso (0,05 %); con el módulo `performance`, 78 ms en 20 s en *debug*; unos 7,5 ms por cada cambio de workspace |
| Inicio del motor | < 500 ms | 14 ms mediana · 15 ms máximo (10 arranques) |
| Cálculo de layouts | < 16 ms | ≈ 0,3 ms el más lento, con 100 ventanas que no caben; ≤ 0,06 ms si caben |
| Cambiar de workspace | Sin objetivo | 66 ms mediana · 108 ms máximo con 10 ventanas, incluidos unos 21 ms de `rheoctl`. La primera vez, 246 ms: arranca el vigilante |
| Recuperar ventanas tras matar el motor | Sin objetivo | 36 ms hasta ver las 10 (una medida) |
| Decidir sobre un atajo | < 1 s, límite de Windows | 0,9 ms la más lenta observada, en compilación de desarrollo |
| Animaciones propias | 60–144 FPS | Sin implementar |
| Abrir el lanzador | < 100 ms | 29 ms mediana · 44 ms máximo en 5 aperturas, incluido arrancar `rheoctl`. La primera, 152 ms |
| Ventana de ajustes | Dentro de los 80 MB | `rheo-ui` con ella abierta y sin barra, 12,8 MB privada, estable tras abrirla 5 veces; 16 ms de CPU en 30 s. Visible en 26 a 258 ms desde `rheoctl`; la primera vez, 406 ms |
| Centro de control | Dentro de los 80 MB | `rheo-ui` sin barra, de 17,6 a 19,5 MB privada en 60 aperturas, sin crecer; 31 ms de CPU en 30 s abierto. Visible en 23 a 37 ms desde `rheoctl`; la primera vez, 476 ms |
| Guía de atajos | Sin objetivo | Visible 8 ms (mediana) después de la señal del motor, 111 ms máximo en 150 veces; no incluye el retardo elegido ni el paso por el hook. `rheo-ui` pasó de 15,9 a 16,5 MB privada en ellas |
| Dock | Dentro de los 80 MB; 0 % de CPU en reposo | Con la barra, `rheo-ui` pasa de 12,9 a 16,8 MB privada; solo con el dock, 16,1 MB. 0 ms de CPU en 15 s en los tres casos. Pasar el ratón de un icono a otro, 1,8 ms de CPU cada vez (1000 veces). En un escritorio aparte, con 7 iconos y 4 ventanas de prueba |
| Barra, dock y lanzador en reserva, en reposo | ≈ 0 % | 141 ms de CPU en 180 s (0,08 %), por el reloj; 14,3 MB privada. Antes de corregir la lista de aplicaciones, 266 ms. En un escritorio aparte |
| Uso real instalado | Dentro de los 80 MB | Unos 25 minutos en el equipo del usuario con la versión anterior: `rheo-ui` hasta 21,9 MB y el motor 1,7 MB; sin tocar el equipo, 127 ms de CPU por minuto (0,2 %) |
| Guardar y aplicar un ajuste | Sin objetivo | 57 ms mediana · 81 ms máximo en 20 cambios con `rheoctl`, sin ventanas que recolocar |
| Lanzador en reserva, sin barra | Dentro de los 80 MB | 5,5 MB privada · 0 ms de CPU en 60 s. Arrancar y listar las aplicaciones, 330 ms de CPU una vez |

**Lectura honesta:** memoria, CPU e inicio del motor, medidos con el tiling y los atajos apagados. Los cambios de workspace, con ventanas de prueba sencillas: una aplicación pesada puede tardar más en repintarse. Estas cifras son la base para detectar regresiones, no una comparación con otros productos.

## Método

`powershell -File scripts/measure.ps1` compila en *release*, usa una carpeta aislada y mide:

- **Inicio:** desde la entrada en `main` hasta tener el escritorio enumerado, según el propio motor. No incluye la carga del ejecutable. Se arranca en caliente, sin vaciar la caché de disco.
- **Memoria privada:** bytes que solo usa el proceso; es la cifra que se compara con el objetivo.
- **Working set:** incluye páginas compartidas con otros procesos; es orientativa.
- **CPU:** tiempo consumido durante el intervalo tras 2 s de asentamiento. Su resolución es de unos 15,6 ms, y depende de que nadie use el equipo.

Condiciones de la medida registrada: i5-12450H, Windows 11 Home 26200, dos monitores (2560×1440 y 1920×1080 al 100 %), 19 ventanas visibles, Rust 1.99, perfil `release`.

## Reglas

- Registrar aquí solo resultados ejecutados, con fecha y condiciones.
- Medir antes y después de añadir una dependencia, un hilo o una suscripción a eventos.
- Layouts: `cargo run --release -p rheo-layout --example bench`. Mide solo el cálculo, no el tiempo que tarda cada aplicación en moverse y repintarse, que no depende de Rheo y está sin medir.
- Teclado: `rheoctl keys` muestra el tiempo de la tecla más lenta desde el arranque. Colocar una ventana tarda al menos 1 ms, porque sus bordes se miden dos veces.

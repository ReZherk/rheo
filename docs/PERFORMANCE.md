# Rendimiento

## Objetivos

Aspiraciones, no garantías.

| Métrica | Objetivo | Medido (2026-12-15) |
|---|---|---|
| Memoria del motor | < 20 MB | 1,6 MB privada · 9,9 MB working set |
| Memoria del entorno residente completo | < 80 MB | No aplica: solo existe el motor |
| CPU en reposo | ≈ 0 % | Entre 0 y 16 ms de CPU en 60 s (0,03 %), el límite de la medida |
| Inicio del motor | < 500 ms | 15 ms mediana · 19 ms máximo (10 arranques) |
| Cálculo de layouts | < 16 ms | ≈ 0,11 ms el más lento (`bsp`), con 100 ventanas |
| Decidir sobre un atajo | < 1 s, límite de Windows | 0,9 ms la más lenta observada, en compilación de desarrollo |
| Animaciones propias | 60–144 FPS | Sin implementar |
| Paleta de comandos visible | < 100 ms | Sin implementar |

**Lectura honesta:** medido con el tiling y los atajos apagados; el motor aún no dibuja. Estas cifras son la base para detectar regresiones, no una comparación con otros productos.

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

# ADR 0012: Direct2D y DirectWrite por software

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Barra, lanzador y paneles necesitan texto nítido, transparencia, animación y poco consumo en reposo.

## Problema

Elegir cómo dibujar las superficies propias sin superar 80 MB en todo el entorno.

## Alternativas evaluadas

- **Electron / WebView2:** rápido de desarrollar; Electron está descartado y WebView2 añade procesos.
- **WinUI 3:** nativo y accesible; runtime adicional y soporte limitado desde Rust.
- **Bibliotecas Rust (egui, Slint, Iced):** productivas; evaluar memoria, accesibilidad y texto.
- **Direct2D con la tarjeta gráfica y DirectComposition:** animaciones fluidas; el controlador gráfico ocupa memoria en cada proceso.
- **Direct2D por software en una ventana con capas:** mismo texto y misma calidad; usa el procesador, y hay que construir controles y accesibilidad.

## Decisión

1. Direct2D y DirectWrite con un destino por software, y `UpdateLayeredWindow` para la transparencia. Solo se dibuja si algo cambia.
2. La interfaz vive en un proceso propio, `rheo-ui.exe`, que compartirán la barra, el lanzador y los paneles.
3. Cada superficie es una `Scene` de `rheo-render`, de la que salen el dibujo, el ratón, el teclado y el árbol de UI Automation.

4. El texto del usuario se escribe en un control `EDIT` de Windows, dentro de una ventana opaca. Así funcionan tildes, métodos de entrada, portapapeles y lectores de pantalla sin reescribirlos. Los resultados siguen el punto 3.

## Justificación

Prototipo con una barra de 1920×30 y el mismo contenido, en *release* (2026-12-15, equipo de [PERFORMANCE.md](../PERFORMANCE.md)):

| | Tarjeta gráfica | Software |
|---|---|---|
| Memoria privada | 64–68 MB | 5,5 MB |
| Primer fotograma | 138 ms | 46–52 ms |
| Repintado, mediana | 1,3–1,5 ms | 1,8–2,0 ms |
| CPU en 30 s de reposo | No apreciable | No apreciable |

La tarjeta gráfica habría gastado sola casi todo el presupuesto de 80 MB sin una mejora visible. El proceso aparte impide que un fallo de la interfaz afecte a las ventanas, y la accesibilidad resultó asumible: unas 300 líneas para todas las superficies. No se prototipó una biblioteca Rust: la pila nativa cumplió los objetivos.

## Consecuencias

`rheo-windows` depende de `windows` para COM. Las animaciones de superficies grandes costarán procesador. El lanzador no es translúcido: un control de Windows no se puede mezclar con una ventana con capas.

## Riesgos

Si la fase 7 necesita paneles grandes animados o desenfoque, habrá que medir de nuevo, quizá usando la tarjeta solo mientras el panel esté abierto.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0007](0007-conservar-dwm.md), [0013](0013-barra-superior.md)

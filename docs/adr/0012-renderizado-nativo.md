# ADR 0012: Direct2D, DirectWrite y DirectComposition

- **Estado:** Propuesta
- **Fecha:** 2026-12-15

## Contexto

Barra, lanzador y paneles necesitan texto nítido, transparencia, animación y poco consumo en reposo.

## Problema

Elegir cómo dibujar las superficies propias sin superar 80 MB en todo el entorno.

## Alternativas evaluadas

- **Electron / WebView2:** rápido de desarrollar; Electron está descartado y WebView2 añade procesos.
- **WinUI 3:** nativo y accesible; runtime adicional y soporte limitado desde Rust.
- **Bibliotecas Rust (egui, Slint, Iced):** productivas; evaluar memoria, accesibilidad y texto.
- **Direct2D, DirectWrite y DirectComposition:** máximo control y mínimo peso; hay que construir controles y accesibilidad.

## Decisión

Dirección preferida: la pila nativa, dibujando solo cuando algo cambia. La fase 5 empezará con un prototipo de barra que mida memoria, CPU y esfuerzo de accesibilidad frente a una biblioteca Rust.

## Justificación

Encaja con Native First y con los objetivos de memoria, pero el coste de accesibilidad puede cambiar la balanza; por eso no está aceptada.

## Consecuencias

Requerirá el crate `windows` por COM. El prototipo decidirá también si la interfaz vive en el proceso del motor o en otro.

## Riesgos

Subestimar UI Automation. Sin accesibilidad no se cumple Accessibility First, así que forma parte del prototipo.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0007](0007-conservar-dwm.md), [0013](0013-barra-superior.md)

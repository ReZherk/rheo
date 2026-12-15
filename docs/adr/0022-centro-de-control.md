# ADR 0022: Centro de control

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La especificación pide un lugar con lo que se cambia a menudo: sonido general y por aplicación, brillo, red, Bluetooth, multimedia, tema y estado de Rheo, que comunique sus limitaciones.

## Problema

Dónde vive, cómo se abre sin la barra y cómo leer el brillo y el volumen de cada aplicación sin trabajo continuo.

## Alternativas evaluadas

- **Una ventana propia, como los ajustes:** se usa un momento y se cierra; una ventana que hay que cerrar estorba.
- **Un panel más de la barra.**
- **Brillo con `IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS`:** más ligero, pero Microsoft recomienda WMI en su lugar.
- **Brillo de monitores externos por DDC/CI:** lento, y muchos monitores responden mal.

## Decisión

1. El centro de control es un panel de la barra. Su botón es el módulo `control`; SUPER+A, `rheoctl control` y el lanzador lo abren donde está el ratón, también sin barra.
2. Los botones que cambian un estado no lo cierran. Desde él se llega a los paneles de red, Bluetooth y volumen por aplicación, y se vuelve.
3. Lo que la barra no sigue lo sigue un segundo `ComputerWatch`, que solo existe con el panel abierto.
4. El brillo se lee y se cambia con WMI (`WmiMonitorBrightness`), y un aviso de energía dice cuándo ha cambiado. Solo alcanza a la pantalla integrada; si no la hay, el panel lo dice.
5. El volumen por aplicación usa las sesiones de Core Audio, agrupadas por ejecutable.
6. No molestar, pantallas, energía y dispositivo de sonido abren Configuración: no hay API pública para cambiarlos, o el cambio necesita más opciones de las que caben.
7. Cada parte del panel conserva su número aunque otras aparezcan, para que el ratón no suelte un deslizador sobre otro.

## Justificación

Reutiliza la ventana, el dibujo, el teclado y la accesibilidad de los paneles. Cerrado no cuesta nada.

## Consecuencias

SUPER+A deja de abrir el panel rápido de Windows con los atajos encendidos; una acción vacía lo devuelve. Abrirlo por primera vez carga WMI en `rheo-ui`.

## Riesgos

- El tema elegido aquí se guarda en `config.toml`, como en los ajustes.
- Quien tenga escrita su lista `[bar] modules` debe añadir `control`.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0013](0013-barra-superior.md), [0020](0020-estado-del-equipo-y-paneles.md), [0021](0021-ajustes-y-temas.md)

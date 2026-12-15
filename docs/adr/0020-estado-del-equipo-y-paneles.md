# ADR 0020: Estado del equipo y paneles

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

La barra debe mostrar y manejar el volumen, la red, Bluetooth, lo que suena y el rendimiento, con detalles en paneles desplegables.

## Problema

Obtener esos datos con API públicas, sin consultarlos continuamente, y sin que una llamada lenta congele la interfaz.

## Alternativas evaluadas

- **Consultar cada pocos segundos:** simple, pero gasta batería y llega tarde.
- **Leerlos en el motor:** mezclaría la gestión de ventanas con algo que solo interesa a la barra, y lo mantendría cargado sin ella.
- **Un hilo propio en `rheo-ui` que recibe los avisos de Windows.**
- **Para los paneles, ventanas con un control nativo por botón:** otra forma de dibujar y de describir lo mismo.

## Decisión

1. `ComputerWatch`, en `rheo-windows`, sigue en un hilo propio solo las partes que la barra muestra, y solo si hay barra. Core Audio y WinRT avisan de los cambios; las órdenes van por el mismo hilo.
2. El rendimiento es lo único que hay que medir. Por eso ese módulo no está activado de forma predeterminada.
3. Los tipos (`Computer`, `Order`) están en `rheo-core`, que los describe sin conocer Windows. Los comparten `rheo-windows` y `rheo-bar`, que no dependen entre sí.
4. Los paneles son una sola ventana reutilizada, dibujada con la misma `Scene` que la barra, con un papel nuevo, `Slider`.
5. Lo que Windows no permite con API públicas abre su propia pantalla: elegir dispositivo de sonido, conectarse a una red, emparejar por Bluetooth, y ver las notificaciones.
6. La lista de módulos viaja en `Status`: la configuración la sigue leyendo solo el motor.

## Justificación

Sin avisos no hay trabajo. Un fallo o una demora de un controlador deja sin datos a un módulo y no a la barra.

## Consecuencias

`rheo-bar` depende de `rheo-core`. `windows` se usa también para WinRT.

## Riesgos

- La intensidad de la señal y los dispositivos Bluetooth conectados no se avisan de forma fiable: se leen al abrir un panel y con cada cambio de la red o de Bluetooth.
- `UserNotificationListener` exige identidad de paquete, que Rheo no tiene. Se puede revisar con el instalador (fase 9).
- `ms-actioncenter:` está registrado en Windows 11, pero Microsoft no lo documenta: si desaparece, la fecha deja de abrir las notificaciones y nada más.
- Apagar Bluetooth desconecta un teclado o un ratón que lo usen; es lo mismo que hacerlo desde Windows.

## Decisiones relacionadas

[0002](0002-apis-publicas-de-windows.md), [0003](0003-arquitectura-orientada-a-eventos.md), [0012](0012-renderizado-nativo.md), [0013](0013-barra-superior.md)

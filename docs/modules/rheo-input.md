# rheo-input

Código: [crates/rheo-input](../../crates/rheo-input)

## Propósito

Decidir qué teclas forman un atajo y cuáles pasan intactas.

## Responsabilidades

Leer y escribir atajos (`super+shift+left`), rechazar los peligrosos, decidir sobre cada tecla y notar que SUPER se mantiene sola.

## Límites

No escucha el teclado ni sabe qué hace cada atajo. De lo primero se encarga [rheo-windows](rheo-windows.md); de lo segundo, [rheo-config](rheo-config.md).

## Arquitectura interna

`lib`: `Chord` (atajo) y `Filter` (decisión). `hold`: `Hold` (SUPER mantenida).

## Dependencias

Ninguna.

## Interfaz pública

`Chord`, `Key`, `Modifiers`, `Filter`, `Verdict`, `Hold`, `HoldStep`.

## Eventos

No aplica.

## Ciclo de vida

`Filter` solo recuerda qué teclas interceptadas siguen pulsadas; `Hold`, si lo está SUPER.

## Concurrencia

Sin hilos propios; `Filter` vive en el hilo del teclado.

## Errores

Un atajo inválido devuelve un mensaje que dice por qué.

## Restricciones

Todo atajo necesita SUPER, Ctrl o Alt, salvo F13 a F24. Reservados: Win+L, Ctrl+Alt+Supr y el de emergencia. Los signos de puntuación no se admiten porque cambian con la distribución del teclado.

## Pruebas

Unitarias, sobre las 256 teclas posibles.

## Rendimiento

Los modificadores solo se consultan si la tecla aparece en algún atajo.

## Seguridad

No almacena lo que se escribe.

## Estado y limitaciones

Sin secuencias de varias teclas, atajos con el ratón ni repetición al mantener pulsado.

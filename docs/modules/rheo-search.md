# rheo-search

Código: [crates/rheo-search](../../crates/rheo-search)

## Propósito

Encontrar aplicaciones y comandos con lo que el usuario lleva escrito.

## Responsabilidades

Comparar textos, ordenar los resultados y ofrecer el catálogo de acciones de Rheo en español e inglés.

## Límites

No conoce Windows, no abre nada, no envía peticiones y no guarda qué se usa. Las aplicaciones, los nombres de los layouts y las cifras de uso los aporta quien lo llama.

## Arquitectura interna

`text` (minúsculas, acentos y comienzos de palabra), `matching` (parecido entre lo escrito y un nombre), `search` (entradas y orden) y `commands` (catálogo).

Parecidos, de mejor a peor:

| Parecido | Ejemplo |
|---|---|
| Exacto | `excel` → Excel |
| Principio del nombre | `visual st` → Visual Studio Code |
| Principio de palabras, en cualquier orden | `code vis` → Visual Studio Code |
| Iniciales o trozos iniciales | `vsc`, `vscode` → Visual Studio Code |
| Dentro de una palabra | `shop` → Photoshop |
| Errata: una con 4 a 7 letras, dos con más | `exel` → Excel |
| Letras en orden y cercanas, desde 3 | `cnfg` → Configuración |

A igual parecido decide el uso; después, el título antes que los alias, el nombre más corto y el alfabeto. Los dos últimos parecidos son conjeturas: solo aparecen si no hay nada mejor. Cada palabra puede encontrarse en un nombre distinto de la misma entrada, y el resultado vale lo que la peor.

## Dependencias

`rheo-ipc`. Las pruebas y el ejemplo usan además `rheo-layout` y `rheo-windows`.

## Interfaz pública

`Entry` (`new`, `with_aliases`, `with_usage`, `title`, `value`), `search`, `Command` y `commands`.

## Eventos

No aplica.

## Ciclo de vida

Las entradas se preparan una vez y se consultan en cada pulsación.

## Concurrencia

Funciones puras.

## Errores

No falla: cualquier texto es válido. Sin letras ni números, devuelve todo, por uso y alfabeto.

## Restricciones

El mismo texto y las mismas entradas dan siempre el mismo orden. Un número nunca se toma por errata de otro. Una acción nueva en `Request` impide compilar las pruebas hasta decidir si entra en el catálogo.

## Pruebas

Unitarias. A mano, sin abrir nada y con las aplicaciones reales: `cargo run --release -p rheo-search --example search -- exel`.

## Rendimiento

Buscar entre 225 entradas tardó entre 0,12 y 2,8 ms en veinte ejecuciones en *release* con cuatro textos distintos; lo más lento, varias palabras.

## Seguridad

No registra ni escribe lo que el usuario teclea ni sus aplicaciones.

## Estado y limitaciones

Nadie lo usa todavía: falta la ventana de Rheo Launch (fase 6). Varias acciones afectan a la ventana enfocada, así que la paleta tendrá que devolver el foco antes de pedirlas. Los acentos se ignoran en los alfabetos latinos europeos; en los demás hay que escribirlos igual. No busca archivos ni ajustes, ni calcula.

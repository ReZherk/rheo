# ADR 0021: Ajustes y temas

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Hasta ahora la configuración solo se cambiaba editando `config.toml`. La especificación pide ajustes gráficos que compartan con ese archivo una única fuente de verdad, y temas.

## Problema

Cambiar el archivo desde una ventana sin estropear lo que el usuario ha escrito en él, y sin que la ventana, el archivo y el motor digan cosas distintas.

## Alternativas evaluadas

- **Guardar los ajustes gráficos en otro archivo:** dos fuentes y una regla de precedencia que habría que explicar.
- **Volver a escribir el archivo entero con `toml`:** borra comentarios, orden y formato.
- **Editar el texto a mano:** frágil con tablas en línea, claves con puntos y comillas.
- **`toml_edit`:** cambia un valor y conserva el resto. Es del mismo proyecto que `toml` y comparte con él el analizador.
- **Que la ventana escriba el archivo:** dos procesos escribiendo, y el motor enterándose después.

## Decisión

1. `rheo_config::edit` cambia una clave con `toml_edit` y valida el resultado completo antes de devolverlo.
2. Solo escribe el motor, al recibir `Request::Configure`, con escritura atómica; después recarga. Un archivo con errores no se toca. Si no hay archivo, parte del de ejemplo, que se explica solo.
3. La ventana lee el archivo y pide cambios de uno en uno. `rheoctl config set|reset` usa la misma orden.
4. Al recargar, `Engine::reconfigure` aplica solo lo que ha cambiado entre las dos configuraciones: lo encendido o elegido a mano entretanto se conserva.
5. El contenido de la ventana está en un crate nuevo, `rheo-settings`, y la ventana es la misma clase de superficie que los paneles, dentro de `rheo-ui`.
6. Los temas son `system`, `dark`, `light` y `amoled`, con un color de énfasis libre. El color del texto que va encima se calcula: negro o blanco, el que mejor se lea. El contraste alto de Windows manda sobre todo ello.

## Justificación

Una sola orden para la ventana, la terminal y lo que venga. Con cualquier color de énfasis, la prueba exige al menos 4,5:1.

## Consecuencias

- `toml_edit` se añade a las dependencias admitidas ([ADR 0014](0014-politica-de-dependencias.md)).
- Una lista escrita en varias líneas pasa a una sola al cambiarla, y pierde los comentarios de dentro.
- Los deslizadores solo guardan al soltarlos: cada cambio escribe en disco y recoloca ventanas.
- Los atajos, los workspaces y las listas de aplicaciones siguen cambiándose en el archivo, que la ventana abre con el Bloc de notas.

## Riesgos

Si el usuario tiene el archivo abierto en un editor y guarda después, pisa lo que cambió la ventana. La mayoría de los editores avisan de que el archivo ha cambiado.

## Decisiones relacionadas

[0004](0004-configuracion-toml.md), [0011](0011-comunicacion-ipc.md), [0012](0012-renderizado-nativo.md), [0014](0014-politica-de-dependencias.md), [0020](0020-estado-del-equipo-y-paneles.md)

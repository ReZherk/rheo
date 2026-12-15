# Estándares de código

`rustfmt`, Clippy sin avisos y las reglas de [AGENTS.md](../AGENTS.md) son obligatorios. Los lints están en `Cargo.toml` y se heredan con `[lints] workspace = true`.

## Errores

- Lo que puede fallar devuelve `Result`. Los mensajes dicen qué se intentaba, no solo qué pasó.
- El motor residente degrada antes que caer: avisa en el registro y continúa si es seguro.
- Ignorar un error es explícito (`let _ =`) y, si no es evidente, se comenta el porqué.
- Desactivar un lint requiere justificarlo junto al código. En pruebas se permiten `unwrap` y `panic`.

## `unsafe`

- Solo en `rheo-windows`, en bloques mínimos y con `// SAFETY:` explicando por qué es correcto.
- Las funciones públicas son seguras con cualquier argumento, incluidos identificadores falsos o caducados.
- Los recursos se liberan con `Drop` (`OwnedHandle` siempre que sea posible).
- Un callback de Windows no entra en pánico, no bloquea y no reserva más de lo imprescindible.

## Estilo

- Lo público de cada crate se documenta; lo privado se comenta solo si el porqué no es obvio.
- Visibilidad mínima. Nada público «por si acaso».
- Coordenadas en píxeles físicos del escritorio virtual. Las unidades lógicas, solo en interfaz y con nombre explícito.
- Los textos estables para máquinas (`as_str`, protocolo, códigos de salida) son un contrato: cambiarlos va al changelog.
- Scripts de PowerShell en ASCII y compatibles con Windows PowerShell 5.1.

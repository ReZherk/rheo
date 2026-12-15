# Sistema de diseño

**Estado:** en uso en la barra, los paneles, el lanzador y los ajustes. Lo demás es una propuesta que se ajustará con cada superficie.

## Carácter

Velocidad, precisión, elegancia y simplicidad. Minimalista y compacto; la información aparece cuando se pide. Inspirado en Omarchy, Hyprland, Niri, macOS y Fluent, sin copiar ninguno.

## Tokens

Unidades lógicas: 1 = 1 píxel al 100 %.

| Token | Valor | Uso |
|---|---|---|
| `bar.height` | 30 | Altura de la barra |
| `gap` | 8 | Separación entre ventanas |
| `border.width` | 1–2 | Borde de ventana |
| `space.1/2/3/4` | 4 / 8 / 12 / 16 | Espaciado |
| `radius.control` / `radius.panel` | 6 / 10 | Esquinas |
| `font.ui` | Segoe UI Variable 13, incluida en Windows 11 | Interfaz |
| `font.mono` | JetBrains Mono 12 (alternativa: Cascadia Mono) | Información técnica |
| `motion.fast` / `motion.normal` | 120 / 200 ms | Estados / paneles |

| Color | Dark | Light | AMOLED |
|---|---|---|---|
| `surface` | `#1B1D21` al 90 % | `#F6F7F9` al 92 % | `#000000` |
| `surface.raised` | `#3A3F48` | `#FFFFFF` | `#24272C` |
| `text` | `#ECEEF1` | `#1B1D21` | `#ECEEF1` |
| `text.muted` | `#B4BAC4` | `#4A515B` | `#B4BAC4` |
| `accent` | Elegido por el usuario; inicial `#5FB3A8` | `#1F7A70` | `#5FB3A8` |

Las pruebas de `rheo-render` exigen 4,5:1 en el texto y 3:1 en el foco de Dark y Light, con un fondo blanco o negro detrás. La barra sigue el modo claro u oscuro de Windows, sus efectos de transparencia, el contraste alto y el tamaño del texto. `[appearance]` permite fijar Dark, Light o AMOLED y otro color de énfasis; el texto que va encima se calcula para que siempre se lea ([ADR 0021](../adr/0021-ajustes-y-temas.md)).

## Componentes y estados

Botón de barra, indicador de workspace, panel desplegable, control deslizante, lista con selección y campo de búsqueda. Todos definen: reposo, *hover*, pulsado, foco de teclado, activo y desactivado. El foco de teclado siempre es visible y distinto de *hover*.

## Accesibilidad

- Contraste mínimo de 4,5:1 en texto y 3:1 en iconos y bordes de foco.
- Todo se alcanza y se acciona con teclado; Escape cierra el panel y devuelve el foco.
- Expuesto a lectores de pantalla mediante UI Automation.
- Respeta las preferencias de Windows: sin animaciones, sin transparencia, contraste alto y tamaño de texto.
- El color nunca es la única señal.

## Iconografía

Monocroma, con la fuente Segoe Fluent Icons de Windows 11. Otras fuentes e iconos deben permitir redistribución; sus licencias se comprobarán antes de incluirlos.

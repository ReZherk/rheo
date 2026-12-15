# Sistema de diseño

**Estado: propuesta.** No existe interfaz gráfica todavía. Estos valores son el punto de partida de la fase 5 y se ajustarán con prototipos reales.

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
| `font.ui` | Inter 13 (alternativa: Segoe UI Variable) | Interfaz |
| `font.mono` | JetBrains Mono 12 (alternativa: Cascadia Mono) | Información técnica |
| `motion.fast` / `motion.normal` | 120 / 200 ms | Estados / paneles |

| Color | Dark | Light | AMOLED |
|---|---|---|---|
| `surface` | `#1B1D21` al 85 % | `#F6F7F9` al 88 % | `#000000` |
| `surface.raised` | `#26292F` | `#FFFFFF` | `#0D0E10` |
| `text` | `#ECEEF1` | `#1B1D21` | `#ECEEF1` |
| `text.muted` | `#A3A9B3` | `#59606B` | `#A3A9B3` |
| `accent` | Elegido por el usuario; inicial `#5FB3A8` | `#1F7A70` | `#5FB3A8` |

El contraste está sin medir; hay que comprobarlo sobre el fondo translúcido en el peor caso.

## Componentes y estados

Botón de barra, indicador de workspace, panel desplegable, control deslizante, lista con selección y campo de búsqueda. Todos definen: reposo, *hover*, pulsado, foco de teclado, activo y desactivado. El foco de teclado siempre es visible y distinto de *hover*.

## Accesibilidad

- Contraste mínimo de 4,5:1 en texto y 3:1 en iconos y bordes de foco.
- Todo se alcanza y se acciona con teclado; Escape cierra el panel y devuelve el foco.
- Expuesto a lectores de pantalla mediante UI Automation.
- Respeta las preferencias de Windows: sin animaciones, sin transparencia, contraste alto y tamaño de texto.
- El color nunca es la única señal.

## Iconografía

Monocroma, trazo uniforme, rejilla de 16. Fuentes e iconos deben permitir redistribución; sus licencias se comprobarán antes de incluirlos.

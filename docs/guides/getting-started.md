# Guía de uso

Rheo está en pre-alfa. Organiza ventanas en mosaico, con atajos de teclado o desde la terminal.

## Instalar

Abre `Rheo-Setup-<versión>.exe` y pulsa «Instalar». Es solo para tu usuario y no pide permisos de administrador. Como aún no tiene firma digital, Windows puede avisar de un editor desconocido si lo has descargado.

«Rheo» queda en el menú Inicio: lo pone en marcha si hace falta y abre sus ajustes. Para actualizar, abre el instalador nuevo: conserva tus ajustes y, si la versión nueva no arranca, deja la anterior.

**Abrir Rheo con Windows** es la primera casilla de los ajustes, apagada hasta que la marques. Si lo desactivas desde el Administrador de tareas, para volver a activarlo quita la marca y ponla otra vez.

## Arrancar y parar

Los comandos de esta guía están en `%LOCALAPPDATA%\Programs\Rheo`. Para usarlos por su nombre, abre ahí la terminal y escribe `.\` delante, por ejemplo `.\rheoctl status`.

```powershell
rheo                 # en segundo plano, sin ventana
rheo --open          # y abre los ajustes, también si ya estaba en marcha
rheo --safe-mode     # ignora la configuración y arranca en pausa
rheoctl stop         # cierre limpio
rheoctl autostart on # abrir Rheo con Windows; off para dejar de hacerlo
```

## Ver qué hace

`rheoctl windows` marca con `*` la ventana enfocada y muestra la decisión sobre cada una:

| Clasificación | Significado |
|---|---|
| `tile` | Participa en el mosaico |
| `float:owned` | Diálogo o emergente de otra ventana |
| `float:fixed-size` | La aplicación no permite redimensionarla |
| `float:fullscreen` | Ocupa toda la pantalla; no se toca |
| `float:user` | La sacaste con `rheoctl float` |
| `ignore:<motivo>` | Rheo no la toca |

## Organizar ventanas

El tiling viene apagado. Al encenderlo, Rheo recoloca **todas** las ventanas marcadas como `tile`:

```powershell
rheoctl tiling on
rheoctl layout list              # master-stack, bsp, columns, rows, grid, monocle, floating
rheoctl layout set grid          # en el workspace en uso
rheoctl layout set grid all      # en todos
rheoctl focus right              # también left, up, down
rheoctl move right               # la pasa a ese lado, la intercambia o la lleva a un monitor vacío
rheoctl resize wider             # narrower, taller, shorter; reset para empezar de nuevo
rheoctl float                    # saca del mosaico la ventana enfocada, o la devuelve
rheoctl tiling off               # todo vuelve a su sitio
```

También con el ratón: arrastra un borde para cambiar el reparto, o arrastra una ventana por su título y las demás le hacen sitio mientras la mueves. En `master-stack`, llevarla al otro lado la añade a esa columna, encima o debajo de la ventana a la que apuntas; si era la única de su lado, se intercambian. En los demás layouts siempre se intercambian.

`float`, `move` y `resize` actúan sobre la ventana enfocada, que suele ser la propia terminal.

Para probar con cautela, limita Rheo a unas pocas aplicaciones con `only_processes = ["notepad.exe"]` en la sección `[windows]`.

Rheo anota dónde estaba cada ventana antes de moverla. Si el motor se cierra de golpe, las ventanas vuelven al arrancarlo de nuevo o con `rheoctl recover`.

Cada monitor puede tener su layout fijo en la sección `[tiling.monitors]`; `rheoctl monitors` muestra los nombres.

Cada programa tiene un tamaño mínimo. Si las ventanas no caben en una columna, Rheo usa varias; si tampoco, las últimas comparten un hueco, una encima de otra, y las flechas pasan de una a otra.

Las ventanas de programas ejecutados como administrador, como el Administrador de tareas, quedan fuera del mosaico y no se ocultan con su workspace: Windows no deja tocarlas. La barra lo indica con un escudo.

## Workspaces

Hay nueve, sin configurar nada. Cada monitor muestra uno; las ventanas de los demás se ocultan, también de la barra de tareas y de Alt+Tab, hasta que vuelves. Funcionan con el tiling encendido o apagado.

```powershell
rheoctl workspace 3              # ir al 3, o a su monitor si ya está a la vista
rheoctl workspace move 3         # enviar allí la ventana enfocada, con sus diálogos
rheoctl workspace next           # siguiente con ventanas; también previous
rheoctl workspace list
```

Cada workspace recuerda su layout mientras Rheo está en marcha. Para darle nombre, layout fijo, monitor o aplicaciones:

```toml
[workspaces.2]
name = "Web"
layout = "monocle"
monitor = '\\.\DISPLAY2'
apps = ["firefox.exe"]           # sus ventanas abren aquí
```

**Ninguna ventana se pierde:** al pausar, parar o si Rheo se cierra de golpe, todas reaparecen solas. Si alguna vez falta una, `rheoctl recover` la muestra.

Al arrancar de nuevo, Rheo vuelve a los workspaces como estaban; borra `%LOCALAPPDATA%\Rheo\workspaces.toml` para empezar de cero. Las paletas de herramientas flotantes de algunos programas no se ocultan con su ventana.

## Barra

```powershell
rheoctl bar on       # una barra en cada monitor; bar off para quitarla
```

A la izquierda, el menú de Rheo y el programa en uso; un clic en él ofrece maximizar, flotar o cerrar su ventana. En el centro, los workspaces: un clic te lleva, y el clic derecho muestra qué hay dentro y permite enviarle la ventana en uso. El relleno indica el de ese monitor y el contorno, el del otro.

A la derecha, según lo que haya: lo que suena, el layout, el tiling, los atajos, la red, Bluetooth, el volumen, la batería y la fecha, que abre las notificaciones y el calendario de Windows. Los símbolos abren un panel con sus opciones; con la rueda del ratón sobre el altavoz cambias el volumen. Cada barra actúa sobre su monitor.

Un panel se cierra con Escape, con un clic fuera o con el mismo botón.

Con los atajos encendidos, SUPER+Shift+B lleva el teclado a la barra: flechas para moverte, Enter para activar, tecla Menú para el clic derecho y Escape para volver.

### Centro de control

El símbolo de los deslizadores, junto a la fecha, reúne lo que se cambia a menudo: red, Bluetooth, tiling, atajos, pausa, volumen general y de cada aplicación, brillo, lo que suena y tema. Con los atajos encendidos se abre con **SUPER+A**; también con `rheoctl control` o desde el lanzador, aunque no haya barra.

El brillo solo funciona con la pantalla del portátil: Windows no ofrece el de los monitores externos. «No molestar», «Pantallas» y «Energía» abren Configuración.

Para tener la barra siempre al arrancar Rheo, en `config.toml`:

```toml
[bar]
enabled = true
# Lo que se ve a la derecha, en orden. También existe "performance".
modules = ["media", "layout", "network", "volume", "battery", "control", "clock"]

[workspaces.2]
name = "Web"
icon = "🌐"
```

Las ventanas se apartan mientras está a la vista y recuperan su espacio al quitarla. Cede ante las aplicaciones a pantalla completa.

## Dock

```powershell
rheoctl dock on       # los programas, abajo en la pantalla principal; dock off para quitarlo
```

Muestra los programas que fijes y, tras una línea, los demás que estén abiertos. Un punto señala los abiertos, y una raya, el que estás usando. Al pasar el ratón se ve el nombre.

- **Clic:** abre el programa o va a su ventana, aunque esté en otro workspace. Otro clic la minimiza o, si tiene varias, pasa a la siguiente.
- **Clic derecho:** dejarlo en el dock, quitarlo, abrir otra ventana o cerrar las que tiene.

La barra de tareas de Windows sigue en su sitio, debajo. Para tenerlo siempre, marca «Mostrar el dock con los programas» en los ajustes. El orden de los fijos es el de `apps`, en la sección `[dock]` de `config.toml`.

## Lanzador

Con los atajos encendidos, **SUPER+Espacio** abre un buscador en la pantalla donde está el ratón. Escribe parte del nombre, aunque sea con erratas («exel»), y pulsa Enter:

| Escribe | Para |
|---|---|
| `exel` | Abrir una aplicación |
| `informe` | Abrir un archivo o una carpeta tuyos, desde tres letras |
| `fondo de pantalla` | Abrir esa página de Configuración de Windows |
| `pausar`, `columnas`, `workspace 3` | Una acción de Rheo |
| `15 % de 80`, `(2 + 3) * 4` | Calcular; Enter copia el resultado |
| `> ping localhost` | Ejecutar un programa con sus argumentos |

 Los workspaces y los layouts cambian en esa misma pantalla; lo demás actúa sobre la ventana que usabas.

Flechas o Tab para elegir otro resultado; Escape, el mismo atajo o un clic fuera para cerrarlo. Sin atajos, se abre con `rheoctl launcher`.

Lo que más eliges sale primero. Ese recuento se guarda solo en tu equipo, en `%LOCALAPPDATA%\Rheo\launcher.toml`, sin lo que escribes ni los archivos que abres. Los archivos se buscan por su nombre en Escritorio, Documentos, Descargas, Imágenes, Música y Vídeos, sin leer su contenido ni guardar la lista en disco; los proyectos de programación y lo oculto quedan fuera. Las dos cosas se apagan en `config.toml`:

```toml
[launcher]
history = false   # también borra el recuento
files = false
```

SUPER+Espacio cambia el idioma del teclado en Windows. Si lo usas, dale otro atajo al lanzador en `config.toml`:

```toml
[keyboard.bindings]
"super+space" = ""
"super+s" = "launcher"
```

## Atajos de teclado

También vienen apagados. SUPER es la tecla Windows:

```powershell
rheoctl keys on      # empezar a usarlos; keys off para dejarlo
rheoctl keys         # lista completa
```

| Atajo | Acción | Atajo | Acción |
|---|---|---|---|
| SUPER+flechas | Cambiar foco | SUPER+Enter | Terminal |
| SUPER+Shift+flechas | Mover ventana | SUPER+E | Explorador |
| SUPER+1…9 | Ir a un workspace | SUPER+Shift+1…9 | Enviar la ventana allí |
| SUPER+Q | Cerrar ventana | SUPER+B | Navegador |
| SUPER+F | Maximizar, o volver | SUPER+Shift+R | Recargar configuración |
| SUPER+V | Sacar del mosaico, o volver | SUPER+Shift+P | Pausar Rheo |
| SUPER+Espacio | Lanzador | | |
| SUPER+T | Siguiente layout | SUPER+Shift+B | Usar la barra con el teclado |
| SUPER+A | Centro de control | | |
| | | **Ctrl+Alt+Win+P** | **Pausar o reanudar, siempre** |

Los demás atajos de Windows siguen igual, y todos vuelven al pausar, parar o cerrarse Rheo. Mientras está en pausa, SUPER+Shift+P no existe: reanuda con Ctrl+Alt+Win+P o `rheoctl resume`.

Si no recuerdas uno, **mantén SUPER** sola casi un segundo: aparece una guía con los que sirven en ese momento, y se va al soltarla. Un toque corto sigue abriendo Inicio. El tiempo se cambia con `rheoctl config set keyboard.guide_ms 500`, y con `0` no aparece nunca.

Para cambiar uno, abre los ajustes, página **Atajos**, y pulsa el botón del que quieras. Marca SUPER, Ctrl, Alt o Mayús, pulsa el botón de la tecla y luego la tecla sola. Antes de guardar dice si se lo quita a otro o si Windows lo usa para algo. «Volver al original» deshace el cambio.

Los que abren programas se añaden en `config.toml`:

```toml
[keyboard]
enabled = true

[keyboard.bindings]
"super+n" = "run notepad.exe"
"super+alt+right" = "resize wider"
"super+e" = ""                      # devuelve este atajo a Windows
```

No funcionan mientras está enfocada una ventana de administrador: Windows no permite ver esas teclas.

## Configurar

Abre los ajustes con `rheoctl settings`, desde el menú de Rheo en la barra o escribiendo «ajustes» en el lanzador: tema y color, lo que se enciende al iniciar, layout, separación, módulos de la barra, lanzador y atajos. Cada cambio se aplica al momento y se guarda en `config.toml`, sin tocar lo demás que hayas escrito.

Desde la terminal:

```powershell
rheoctl config set appearance.theme amoled   # system, dark, light
rheoctl config set appearance.accent "#DE5A55"
rheoctl config reset appearance.accent       # vuelve al valor predeterminado
```

Los atajos para abrir programas, los workspaces y las aplicaciones excluidas se cambian en el archivo. Si aún no existe, copia [rheo.example.toml](../../configs/rheo.example.toml) a `%APPDATA%\Rheo\config.toml`, edítalo y ejecuta `rheoctl reload`. Si contiene un error, Rheo lo indica y conserva la configuración anterior.

## Si algo va mal

1. `rheoctl doctor` revisa el sistema, la configuración y la última ejecución.
2. `rheoctl recover` aparta una configuración rota (sin borrarla), restaura la última válida, muestra las ventanas ocultas, las devuelve a su sitio y sale del modo seguro. Se puede repetir sin riesgo.
3. El registro está en `%LOCALAPPDATA%\Rheo\logs\rheo.log`.

Tras tres fallos seguidos, Rheo arranca en modo seguro: valores predeterminados y en pausa.

## Desinstalar

En Configuración → Aplicaciones → Aplicaciones instaladas, busca Rheo y pulsa «Desinstalar». Las ventanas vuelven a su sitio. Tus ajustes se conservan por si vuelves, salvo que marques «Borrar también mis ajustes».

Si lo usabas sin instalar: `rheoctl autostart off`, `rheoctl stop`, borra los ejecutables y, si quieres, `%APPDATA%\Rheo` y `%LOCALAPPDATA%\Rheo`.

# Guía de uso

Rheo está en pre-alfa. Organiza ventanas en mosaico desde la terminal; los atajos de teclado llegarán en la fase 3.

## Arrancar y parar

```powershell
rheo                 # primer plano; Ctrl+C para salir
rheo --safe-mode     # ignora la configuración y arranca en pausa
rheoctl stop         # cierre limpio desde otra terminal
```

Sin ventana de consola: `Start-Process rheo -WindowStyle Hidden`.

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
rheoctl layout set grid
rheoctl focus right              # también left, up, down
rheoctl move right               # intercambia, o lleva la ventana a un monitor vacío
rheoctl float                    # saca del mosaico la ventana enfocada, o la devuelve
rheoctl tiling off               # todo vuelve a su sitio
```

`float` y `move` actúan sobre la ventana enfocada, que suele ser la propia terminal.

Para probar con cautela, limita Rheo a unas pocas aplicaciones con `only_processes = ["notepad.exe"]` en la sección `[windows]`.

Rheo anota dónde estaba cada ventana antes de moverla. Si el motor se cierra de golpe, las ventanas vuelven al arrancarlo de nuevo o con `rheoctl recover`.

Limitaciones actuales: el mismo layout para todos los monitores, no se puede cambiar el tamaño de los huecos arrastrando, y una aplicación con un tamaño mínimo mayor que su hueco se solapa con la vecina.

## Configurar

No hace falta ningún archivo. Para cambiar algo, copia [rheo.example.toml](../../configs/rheo.example.toml) a `%APPDATA%\Rheo\config.toml`, edítalo y ejecuta `rheoctl reload`. Si contiene un error, Rheo lo indica y conserva la configuración anterior.

## Si algo va mal

1. `rheoctl doctor` revisa el sistema, la configuración y la última ejecución.
2. `rheoctl recover` aparta una configuración rota (sin borrarla), restaura la última válida, devuelve las ventanas a su sitio y sale del modo seguro. Se puede repetir sin riesgo.
3. El registro está en `%LOCALAPPDATA%\Rheo\logs\rheo.log`.

Tras tres fallos seguidos, Rheo arranca en modo seguro: valores predeterminados y en pausa.

## Desinstalar

`rheoctl stop`, borra los ejecutables y, si quieres, `%APPDATA%\Rheo` y `%LOCALAPPDATA%\Rheo`. No hay nada más en el sistema.

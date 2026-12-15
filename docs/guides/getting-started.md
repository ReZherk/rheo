# Guía de uso

Rheo está en pre-alfa: por ahora **solo observa**. Sirve para comprobar cómo clasificará tus ventanas cuando llegue el tiling.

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
| `tile` | Participará en el mosaico |
| `float:owned` | Diálogo o emergente de otra ventana |
| `float:fixed-size` | La aplicación no permite redimensionarla |
| `ignore:<motivo>` | Rheo no la tocará |

## Configurar

No hace falta ningún archivo. Para cambiar algo, copia [rheo.example.toml](../../configs/rheo.example.toml) a `%APPDATA%\Rheo\config.toml`, edítalo y ejecuta `rheoctl reload`. Si contiene un error, Rheo lo indica y conserva la configuración anterior.

## Si algo va mal

1. `rheoctl doctor` revisa el sistema, la configuración y la última ejecución.
2. `rheoctl recover` aparta una configuración rota (sin borrarla), restaura la última válida y sale del modo seguro. Se puede repetir sin riesgo.
3. El registro está en `%LOCALAPPDATA%\Rheo\logs\rheo.log`.

Tras tres fallos seguidos, Rheo arranca en modo seguro: valores predeterminados y en pausa.

## Desinstalar

`rheoctl stop`, borra los ejecutables y, si quieres, `%APPDATA%\Rheo` y `%LOCALAPPDATA%\Rheo`. No hay nada más en el sistema.

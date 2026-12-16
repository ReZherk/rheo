# ADR 0025: Instalador propio por usuario

- **Estado:** Aceptada
- **Fecha:** 2026-12-15

## Contexto

Instalar Rheo era compilar, copiar ejecutables y arrancarlos desde una terminal. La especificación pide instalación, inicio automático opcional, desinstalación limpia y que una actualización fallida vuelva a la versión anterior.

## Problema

Instalar sin administrador, actualizar con Rheo en marcha sin perder ventanas ni dejarlo roto, y desinstalar sin rastro.

## Alternativas evaluadas

- **MSIX:** exige firma para instalarse y limita lo que Rheo puede hacer con otros procesos.
- **MSI (WiX), Inno Setup o NSIS:** resuelven bien copiar y registrar, pero son otra herramienta y otro lenguaje que instalar para compilar, y parar el motor, comprobar que el nuevo responde y volver atrás habría que escribirlo igual.
- **Un script de PowerShell:** frágil según la política de ejecución y sin entrada en «Aplicaciones instaladas» que funcione con un clic.
- **Servicio o tarea programada para el inicio:** más permisos de los necesarios.

## Decisión

1. Un programa, `rheo-setup`, con los demás archivos añadidos detrás, su longitud, una suma de comprobación y una marca. `scripts/package.ps1` lo genera en `dist`. Sin la marca se niega a instalar.
2. Instala en `%LOCALAPPDATA%\Programs\Rheo`, crea la entrada «Rheo» del menú Inicio y se registra en «Aplicaciones instaladas», todo en el usuario actual.
3. **Actualizar:** los archivos nuevos se escriben al lado y se comprueba que el motor nuevo arranca con `--version`. Solo entonces se para el que está en marcha, se renombran los antiguos a `.old` y se colocan los nuevos. Si Rheo estaba abierto, debe responder con la versión nueva; si no, vuelven los antiguos y se abre el anterior.
4. **Desinstalar** con una copia de `rheo-setup` sin los archivos: para el motor, que devuelve las ventanas, y quita el inicio automático, la entrada del menú, los programas y el registro. Los ajustes se conservan salvo que se marque lo contrario. Solo borra lo que Rheo escribe.
5. Windows no deja que un programa se borre mientras se ejecuta: lo hace `cmd.exe` al terminar.
6. **Inicio automático:** el valor «Rheo» de la clave `Run` del usuario. No está en `config.toml`: Windows es la única fuente, y los ajustes y `rheoctl autostart` la leen y la cambian. Apagado hasta que se pide.
7. `rheo.exe` deja de ser una aplicación de consola, porque al abrirse con Windows mostraría una ventana negra. Se para con `rheoctl stop`. Con `--open` abre además los ajustes, también si ya estaba en marcha: es lo que hace la entrada del menú Inicio.
8. Las ventanas son las de Windows (`TaskDialogIndirect`).

## Justificación

Lo difícil de instalar Rheo es lo que ya sabe hacer Rheo: parar devolviendo las ventanas y comprobar que responde. No se añade ninguna dependencia.

## Consecuencias

Es la autorización explícita que pedía el [ADR 0006](0006-reversibilidad.md) para escribir en el registro: solo esos valores, y solo al instalar o al marcar la casilla. Ctrl+C ya no para el motor.

## Riesgos

- Sin firma, Windows avisa al abrir un instalador descargado. La firma depende de publicar el proyecto.
- La suma detecta una descarga dañada, no a quien quiera engañar.
- Un corte de corriente en el instante de cambiar los archivos puede mezclar versiones; instalar otra vez lo arregla.
- Lo que anota el Administrador de tareas al desactivar el inicio no está documentado. Si cambiara, la casilla podría mostrar un estado falso; marcarla lo seguiría activando.

No hay actualizaciones por internet: exigen publicar Rheo y firmarlas. Tampoco migraciones, porque solo existe la versión 1 de la configuración.

## Decisiones relacionadas

[0004](0004-configuracion-toml.md), [0006](0006-reversibilidad.md), [0014](0014-politica-de-dependencias.md)

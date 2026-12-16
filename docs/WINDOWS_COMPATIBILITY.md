# Compatibilidad y límites de Windows

Qué permite Windows y cómo lo sabemos. **Comprobado**: ejecutado en el equipo de desarrollo (Windows 11 Home, build 26200, 2026-12-15). **Documentado**: Microsoft Learn. **Por verificar**: conocimiento general sin prueba propia; hay que comprobarlo antes de depender de ello.

Versión mínima: Windows 11, build 22000. No se ha probado en otras builds, en ARM64 ni con escalados distintos del 100 %.

## Ventanas

| Hecho | Origen | Consecuencia |
|---|---|---|
| `GetWindowRect` incluye bordes invisibles; `DWMWA_EXTENDED_FRAME_BOUNDS` da lo que se ve | Comprobado | `frame` usa DWM y `place` compensa la diferencia, medida en cada ventana |
| `SetWindowPos` con `SWP_ASYNCWINDOWPOS` no espera a la ventana si es de otra cola de entrada | [Documentado](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwindowpos) | Comprobado: una aplicación colgada no retrasa ni el tiling ni el cierre |
| `DeferWindowPos` exige el mismo padre y, si falla, se abandona el lote | [Documentado](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-deferwindowpos) | No se usa ([ADR 0016](adr/0016-colocacion-de-ventanas.md)) |
| `SetForegroundWindow` solo funciona bajo ciertas condiciones, y aun así puede negarse | [Documentado](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setforegroundwindow) | `rheoctl focus` funcionó en las pruebas, autorizando antes al motor con `AllowSetForegroundWindow`, pero puede fallar e informa de ello |
| Un proceso no puede mover ventanas de otro con más integridad (UIPI) | Comprobado con un motor de integridad baja y con el Administrador de tareas | La ventana pasa a `ignore:access-denied`, la barra lo indica y el resto sigue. `uiAccess` quizá lo permita; exige firma e instalación en Archivos de programa (fase 9) |
| `ShowWindowAsync(SW_SHOWNOACTIVATE)` saca a una ventana de maximizada sin activarla; volver a maximizarla la activa, salvo si vuelve desde minimizada | Comprobado | `restore` la minimiza y la recupera para no robar el foco |
| `WM_GETMINMAXINFO` enviado a otro proceso devuelve su tamaño mínimo | Comprobado con Edge, ChatGPT, Orca y el Explorador | El layout respeta los mínimos; se limita a 50 ms por ventana |
| Las aplicaciones UWP aparecen como `ApplicationFrameHost.exe` | Por verificar | Las reglas por proceso no las distinguen todavía |
| `DWMWA_BORDER_COLOR` y esquinas desde 22000; `DWMWA_SYSTEMBACKDROP_TYPE` desde 22621 | [Documentado](https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute) | Bordes nativos viables; el fondo translúcido necesita alternativa en 22000 |

## Eventos

| Hecho | Origen |
|---|---|
| `SetWinEventHook` fuera de contexto entrega en orden, en el hilo que se suscribió, y requiere bucle de mensajes | [Documentado](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwineventhook) · Comprobado |
| Las ventanas *message-only* no reciben difusiones como `WM_DISPLAYCHANGE` | Por verificar; se usa una ventana oculta de nivel superior |
| `WM_DISPLAYCHANGE`, `WM_ENDSESSION` y reanudación llegan a nuestra ventana | Por verificar: requiere cambiar monitores, cerrar sesión o suspender |

## Teclado

| Hecho | Origen | Consecuencia |
|---|---|---|
| **Todos** los atajos SUPER propuestos, y Alt+Tab, están ya registrados: `RegisterHotKey` devuelve 1409 | Comprobado | Hace falta `WH_KEYBOARD_LL` ([ADR 0008](adr/0008-motor-de-teclado.md)) |
| Con Win solo quedaban libres J e Y; Win+Ctrl+Alt está libre para letras y números | Comprobado | `RegisterHotKey` sirve para un atajo de emergencia independiente |
| Si el hook supera el límite (máximo 1000 ms), Windows lo elimina en silencio y no hay forma de saberlo | [Documentado](https://learn.microsoft.com/windows/win32/winmsg/lowlevelkeyboardproc) | Hilo dedicado, sin trabajo en el callback, y vigilancia propia |
| Windows niega `SetForegroundWindow` a un proceso en segundo plano, también si la orden nace en su hook; lo concede a quien recibe un atajo de `RegisterHotKey` | Comprobado con el equipo en uso | El hook inserta una tecla neutra registrada como atajo propio ([ADR 0017](adr/0017-atajos-sin-estado-y-foco.md)) |
| Soltar Win sin otra tecla en medio abre Inicio | Comprobado que la tecla neutra lo evita | La misma tecla neutra |
| AltGr se comunica como Ctrl + Alt derecha | Por verificar con un teclado físico | La Alt derecha nunca forma parte de un atajo |
| `GetWindowRect` y `DWMWA_EXTENDED_FRAME_BOUNDS` no son coherentes entre sí mientras la ventana se mueve | Comprobado | Los bordes se miden hasta que se repiten |
| F12 está reservada para el depurador | [Documentado](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-registerhotkey) | No ofrecerla como atajo |
| Ctrl+Alt+Supr y Win+L no se pueden interceptar | Por verificar | No ofrecerlas |
| El hook no ve teclas dirigidas a ventanas elevadas | Por verificar | SUPER no funcionará sobre ellas |

## Workspaces

| Hecho | Origen |
|---|---|
| `DWMWA_CLOAK` sobre una ventana de otro proceso devuelve `E_ACCESSDENIED` (0x80070005) | Comprobado |
| `IVirtualDesktopManager` solo consulta el escritorio de una ventana y la mueve; no crea, enumera ni cambia escritorios, y Microsoft desaconseja cambiar al usuario automáticamente | [Documentado](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-ivirtualdesktopmanager) |
| `SW_HIDE` y `SW_SHOWNA` funcionan sobre ventanas ajenas, conservan posición, maximizado y minimizado, y mostrar no activa | Comprobado |
| Una ventana oculta se puede mover; si queda fuera de los monitores, sigue fuera al mostrarla | Comprobado. Al mostrar, Rheo la acerca |
| Una ventana situada fuera de los monitores que se maximiza reaparece en uno de ellos | Comprobado |
| Una ventana maximizada ignora `SetWindowPlacement` hacia otro monitor si no deja antes de estarlo | Comprobado |
| Terminar el árbol de procesos no alcanza a un proceso cuyo padre ya terminó | Comprobado con `taskkill /T` |
| Si Windows recoloca las ventanas ocultas al perder un monitor | Por verificar; no se depende de ello |

Consecuencias en el [ADR 0009](adr/0009-estrategia-de-workspaces.md) y el [ADR 0018](adr/0018-workspaces-y-watchdog.md).

## Aplicaciones instaladas

| Hecho | Origen | Consecuencia |
|---|---|---|
| La carpeta [`AppsFolder`](https://learn.microsoft.com/windows/win32/shell/knownfolderid) contiene las aplicaciones clásicas y las de la Store, con su nombre en el idioma del usuario | Comprobado | Una sola fuente para el lanzador |
| `shell:AppsFolder\<identificador>` designa cada una de ellas | Comprobado: los 166 destinos del equipo se resuelven al mismo nombre | Es lo que recibe `launch`; abrirlos de verdad está por verificar |
| El identificador no siempre es un AppUserModelID con `!`: también hay rutas y direcciones | Comprobado | Se trata como texto opaco |
| Enumerar la carpeta cuesta más de medio segundo, también al repetirlo y con `IShellFolder` | Comprobado | Se lista en segundo plano y se conserva el resultado |

## Lanzador

| Hecho | Origen | Consecuencia |
|---|---|---|
| `SUPER+Espacio` cambia el idioma del teclado en Windows | [Documentado](https://support.microsoft.com/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec) | Con los atajos de Rheo encendidos abre el lanzador; se puede devolver a Windows con una acción vacía |
| `AllowSetForegroundWindow` deja que `rheo-ui` tome el foco aunque el atajo lo reciba el motor | Comprobado con pulsaciones simuladas | El lanzador recibe lo que se escribe sin hacer clic |
| Las carpetas de búsqueda del shell (`search-ms:` e `ISearchFolderItemFactory`) | Comprobado: la primera falla fuera de Explorer y la segunda no respondió en más de 6 minutos | No se usan |
| El índice de Windows no tiene por qué contener los archivos del usuario | Comprobado: no encontró nombres que sí existían | Rheo lee los nombres de las carpetas personales: unos 5400 archivos en 0,1 s |
| `IShellItemImageFactory` no dice si los colores vienen multiplicados por la opacidad | Comprobado: en `explorer.exe` no lo están | Se deduce de los píxeles |
| Los controles clásicos no admiten texto de ayuda sin un manifiesto | Documentado para `EM_SETCUEBANNER` | Rheo lo dibuja sobre el campo vacío |

## Barra y shell

| Hecho | Origen | Consecuencia |
|---|---|---|
| Un AppBar reserva espacio del escritorio y debe ceder ante aplicaciones a pantalla completa | [Documentado](https://learn.microsoft.com/windows/win32/shell/application-desktop-toolbars) | Base de Rheo Bar |
| Al morir el proceso de un AppBar, Windows libera su espacio en menos de 100 ms | Comprobado | Matar la barra no deja un hueco |
| `SHAppBarMessage` no vuelve hasta recolocar el escritorio; de 0,5 a 1 s por monitor con muchas ventanas | Comprobado | La barra se dibuja antes de reservar. Solo ocurre al mostrarla y quitarla |
| Un clic en una ventana `WS_EX_NOACTIVATE` no quita el foco a la aplicación en uso | Comprobado | Los botones de la barra actúan sobre la ventana enfocada |
| Crear un dispositivo Direct3D por hardware cuesta unos 60 MB por proceso con esta tarjeta | Comprobado | Dibujo por software ([ADR 0012](adr/0012-renderizado-nativo.md)) |
| Shell Launcher solo existe en Enterprise, Education e IoT Enterprise | [Documentado](https://learn.microsoft.com/windows/configuration/shell-launcher/) | En Home y Pro no hay mecanismo soportado para reemplazar Explorer; Immersive no puede depender de ello |
| No hay API pública para ocultar la barra de tareas; ocultar su ventana funciona, pero no está soportado | Por verificar | Fase 8, siempre con restauración previa |

## Estado del equipo

| Hecho | Origen | Consecuencia |
|---|---|---|
| Core Audio avisa de cada cambio de volumen y de dispositivo predeterminado | Comprobado que se lee; documentado que avisa | Sin consultas periódicas |
| No hay API pública para cambiar el dispositivo de sonido predeterminado | Documentado por omisión | El panel abre Configuración |
| `Windows.Devices.Radios` permite a un programa de escritorio leer Bluetooth y pide permiso para cambiarlo | Comprobado: permiso concedido sin preguntar. Apagar y encender, por verificar | Botón en el panel |
| `NetworkInformation` da el nombre, el tipo y las barras de señal sin permisos | Comprobado con cable; con Wi-Fi, por verificar | Módulo de red |
| `GlobalSystemMediaTransportControlsSessionManager` funciona sin empaquetar | Comprobado que responde; con música sonando, por verificar | Módulo multimedia |
| `WmiMonitorBrightness` lee y cambia el brillo sin permisos de administrador, solo en la pantalla integrada | Comprobado pidiendo el mismo brillo que había; [documentado](https://learn.microsoft.com/windows/win32/wmicoreprov/wmisetbrightness-method-in-class-wmimonitorbrightnessmethods). Ver el cambio, por verificar | Deslizador en el centro de control |
| Core Audio da el volumen de cada aplicación (`IAudioSessionManager2`) | Comprobado que se lee; cambiarlo, por verificar | Volumen por aplicación |
| No hay API pública para activar «No molestar» | Documentado por omisión | El botón abre Configuración |
| `SUPER+A` abre el panel rápido de Windows | [Documentado](https://support.microsoft.com/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec) | Con los atajos de Rheo abre el centro de control; se puede devolver |
| `UserNotificationListener` exige identidad de paquete | [Documentado](https://learn.microsoft.com/windows/apps/design/shell/tiles-and-notifications/notification-listener) | Las notificaciones las muestra Windows |
| `ms-actioncenter:` está registrado | Comprobado en el registro; abrirlo, por verificar | Lo abre la fecha de la barra |

## Instalación

| Hecho | Origen | Consecuencia |
|---|---|---|
| Un programa en marcha se puede renombrar, pero no borrar | Comprobado | Actualizar aparta los archivos antiguos con otro nombre y los borra al final |
| Una copia temporal abierta con `FILE_FLAG_DELETE_ON_CLOSE` no se borra sola | Comprobado en Windows 11 26200 | `cmd.exe` borra el desinstalador cuando termina |
| `TaskDialogIndirect` necesita un manifiesto con la versión 6 de los controles comunes | [Documentado](https://learn.microsoft.com/windows/win32/api/commctrl/nf-commctrl-taskdialogindirect) | `rheo-setup` lo incluye |
| La clave `Run` del usuario abre programas al iniciar sesión sin permisos | [Documentado](https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys); un inicio de sesión real, por verificar | «Abrir Rheo con Windows» |

## Compositor

DWM no se puede reemplazar. Rheo anima libremente **sus** superficies; una ventana ajena solo se «anima» con muchos cambios de posición, que cada aplicación debe repintar. Por eso las animaciones de ventanas serán opcionales ([ADR 0007](adr/0007-conservar-dwm.md)).

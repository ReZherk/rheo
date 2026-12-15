# Modelo de hilos

| Hilo | Trabajo | Bloqueado en |
|---|---|---|
| Principal | Posee todo el estado; procesa mensajes de uno en uno | Canal de mensajes |
| `rheo-events` | Bucle de mensajes Win32; convierte callbacks en eventos | `GetMessage` |
| `rheo-keyboard` | Decide sobre cada tecla con prioridad alta; sin atajos activos no ve el teclado | `GetMessage` |
| `rheo-launch` | Abre un programa y termina | El shell de Windows |
| `rheo-control` | Atiende el pipe, un cliente cada vez | Conexión o parada |

Windows añade hilos propios (por ejemplo, el de Ctrl+C) y su grupo de hilos.

## Reglas

- Los hilos se comunican por canales `mpsc`. No hay `Mutex` sobre el estado del motor; el único `Mutex` protege el archivo de registro.
- Los callbacks de Windows solo envían un mensaje y vuelven.
- Los hooks se instalan y se liberan en el mismo hilo, como exige Windows.
- Toda espera sobre un cliente externo tiene plazo. Un cliente mudo ocupa el pipe 2 s como máximo.
- En reposo no despierta nadie. La única espera con plazo del motor es la que confirma la estabilidad a los 60 s del arranque, una sola vez.

## Teclado

`rheo-keyboard` no comparte bucle con `rheo-events` porque Windows elimina el hook si tarda ([ADR 0008](../adr/0008-motor-de-teclado.md)). El atajo de emergencia llega por `rheo-events`, que ordena soltar el teclado **antes** de avisar al hilo principal: funciona aunque este se haya bloqueado.

## Interfaz

`rheo-ui.exe` tiene un hilo propio que espera a la vez a sus ventanas, a las dos señales del motor y al fin del motor, y despierta una vez por minuto para el reloj solo si hay barra. Las aplicaciones, los archivos y los iconos del lanzador se leen en otros hilos, que avisan al terminar. Con barra, un hilo más sigue el estado del equipo: duerme hasta que Windows avisa, salvo con el módulo `performance`, que mide cada 3 s ([ADR 0020](../adr/0020-estado-del-equipo-y-paneles.md)). Windows añade hilos para dibujar y para la accesibilidad.

## Vigilante

`rheo-watchdog.exe` tiene un solo hilo, bloqueado en el proceso del motor. El motor espera a que confirme que vigila, una vez, antes de ocultar la primera ventana.

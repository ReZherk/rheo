# Modelo de hilos

| Hilo | Trabajo | Bloqueado en |
|---|---|---|
| Principal | Posee todo el estado; procesa mensajes de uno en uno | Canal de mensajes |
| `rheo-events` | Bucle de mensajes Win32; convierte callbacks en eventos | `GetMessage` |
| `rheo-control` | Atiende el pipe, un cliente cada vez | Conexión o parada |

Windows añade hilos propios (por ejemplo, el de Ctrl+C) y su grupo de hilos.

## Reglas

- Los hilos se comunican por canales `mpsc`. No hay `Mutex` sobre el estado del motor; el único `Mutex` protege el archivo de registro.
- Los callbacks de Windows solo envían un mensaje y vuelven.
- Los hooks se instalan y se liberan en el mismo hilo, como exige Windows.
- Toda espera sobre un cliente externo tiene plazo. Un cliente mudo ocupa el pipe 2 s como máximo.
- En reposo no despierta nadie. La única espera con plazo del motor es la que confirma la estabilidad a los 60 s del arranque, una sola vez.

## Fase 3

El hook de teclado necesitará un **hilo propio** con prioridad alta que no comparta bucle con `rheo-events`: Windows lo elimina en silencio si tarda demasiado ([ADR 0008](../adr/0008-motor-de-teclado.md)).

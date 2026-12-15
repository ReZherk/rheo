# Arquitectura

Punto de entrada. Cada tema tiene un único documento de referencia:

| Tema | Documento |
|---|---|
| Visión general y procesos | [system-overview.md](architecture/system-overview.md) |
| Eventos | [event-system.md](architecture/event-system.md) |
| Estado | [state-management.md](architecture/state-management.md) |
| Hilos | [threading-model.md](architecture/threading-model.md) |
| IPC | [ipc-protocol.md](architecture/ipc-protocol.md) |
| Dependencias entre crates | [dependency-rules.md](architecture/dependency-rules.md) |
| Recuperación | [ADR 0010](adr/0010-estrategia-de-recuperacion.md) y [rheo-recovery](modules/rheo-recovery.md) |
| Cada módulo | [modules/](modules/README.md) |

Tres ideas sostienen el diseño:

1. **Las decisiones son puras.** `rheo-core` decide sin conocer Windows; `rheo-windows` informa sin decidir.
2. **Los eventos son avisos, no datos.** Ante cualquier aviso, el motor vuelve a preguntar el estado real.
3. **El estado tiene un solo dueño.** Un hilo lo posee; el resto le envía mensajes. No hay bloqueos compartidos.

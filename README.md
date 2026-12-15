# Rheo

**Redefining the Windows Desktop.** Entorno de escritorio nativo con tiling para Windows 11, escrito en Rust. Del griego Ῥέω, «fluir».

> **Estado: pre-alfa.** El motor observa y clasifica ventanas y monitores, pero **todavía no mueve ni modifica ninguna ventana**. El detalle real está en [docs/PROJECT_STATUS.md](docs/PROJECT_STATUS.md).

## Probarlo

Requisitos: Windows 11 de 64 bits, Rust estable y las Build Tools de Visual Studio (C++).

```powershell
cargo build --release
.\target\release\rheo.exe            # motor; Ctrl+C para salir
.\target\release\rheoctl.exe status  # desde otra terminal
.\target\release\rheoctl.exe windows
```

No necesita configuración, permisos de administrador ni instalación, y no modifica el sistema. Más en la [guía de uso](docs/guides/getting-started.md).

## Documentación

| Quiero… | Documento |
|---|---|
| Entender qué será Rheo | [Visión](docs/VISION.md) · [Especificación](docs/SPECIFICATION.md) |
| Saber qué funciona hoy | [Estado](docs/PROJECT_STATUS.md) · [Roadmap](ROADMAP.md) |
| Entender el código | [Arquitectura](docs/ARCHITECTURE.md) · [Módulos](docs/modules/README.md) · [Decisiones](docs/adr/README.md) |
| Contribuir | [Contribuir](CONTRIBUTING.md) · [Desarrollo](docs/DEVELOPMENT.md) |
| Trabajar con un agente de IA | [AGENTS.md](AGENTS.md) |
| Informar de una vulnerabilidad | [Seguridad](SECURITY.md) |

## Licencia

Pendiente de decidir. Hasta entonces no se concede ningún permiso de uso o redistribución.

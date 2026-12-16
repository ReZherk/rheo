# Rheo

**Redefining the Windows Desktop.** Entorno de escritorio nativo con tiling para Windows 11, escrito en Rust. Del griego Ῥέω, «fluir».

> **Estado: pre-alfa.** Organiza ventanas en mosaico y en workspaces, con atajos de teclado o desde la terminal, y apagado hasta que lo pidas. Incluye barra, dock, lanzador, centro de control y ventana de ajustes. El detalle real está en [docs/PROJECT_STATUS.md](docs/PROJECT_STATUS.md).

## Probarlo

Requisitos: Windows 11 de 64 bits, Rust estable y las Build Tools de Visual Studio (C++).

Para instalarlo, `powershell -ExecutionPolicy Bypass -File scripts/package.ps1` crea `dist\Rheo-Setup-0.1.0.exe`. Para probarlo sin instalar:

```powershell
cargo build --release
.\target\release\rheo.exe            # motor, en segundo plano
.\target\release\rheoctl.exe status
.\target\release\rheoctl.exe tiling on    # organiza tus ventanas
.\target\release\rheoctl.exe keys on      # atajos: SUPER+flechas, SUPER+1…9
.\target\release\rheoctl.exe tiling off   # las devuelve a su sitio
.\target\release\rheoctl.exe stop
```

No necesita configuración ni permisos de administrador, y sin instalar no modifica el sistema. Anota cómo deshacer cada cambio antes de mover u ocultar una ventana. Más en la [guía de uso](docs/guides/getting-started.md).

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

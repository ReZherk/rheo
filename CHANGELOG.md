# Changelog

Formato de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [versionado semántico](https://semver.org/lang/es/).

## [Sin publicar]

### Añadido

- Motor residente `rheo`: observa ventanas, foco y monitores mediante eventos y clasifica cada ventana. No modifica ninguna.
- CLI `rheoctl`: `status`, `windows`, `monitors`, `pause`, `resume`, `reload`, `stop`, `doctor` y `recover`.
- Configuración TOML versionada, validada, opcional y con copia de la última válida.
- Modo seguro automático tras tres ejecuciones fallidas seguidas, o manual con `rheo --safe-mode`.
- IPC local versionado, restringido al usuario actual.
- Documentación, ADR, validaciones automáticas y CI.

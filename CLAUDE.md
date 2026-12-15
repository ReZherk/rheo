# CLAUDE.md

Las instrucciones de este repositorio están en @AGENTS.md. Léelas antes de empezar; aquí solo va lo específico de Claude Code.

- Validación completa: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1`
- Compilar solo lo afectado mientras iteras: `cargo test -p <crate>`
- Ejecuta el motor en segundo plano con `RHEO_HOME` apuntando a una carpeta temporal y termínalo con `rheoctl stop`.

# rheo-config

Código: [crates/rheo-config](../../crates/rheo-config)

## Propósito

Definir qué se puede configurar y dónde están los archivos.

## Responsabilidades

Esquema, valores predeterminados, validación, versión y rutas.

## Límites

No lee ni escribe archivos de configuración: recibe texto. De eso se encarga [rheo-recovery](rheo-recovery.md).

## Arquitectura interna

`lib` (esquema y validación), `keyboard` (atajos predeterminados, acciones y qué cambiar para reasignarlos), `workspaces` y `paths` (ubicaciones y `RHEO_HOME`).

## Dependencias

`rheo-layout` (nombres de layouts), `rheo-input` (atajos), `rheo-ipc` (comandos que ejecutan), `serde`, `toml`.

## Interfaz pública

`Config::parse`, `edit` (cambia una clave y conserva el resto), `EXAMPLE`, `Config` y sus secciones, `Workspace`, `Action`, `Binding`, `Change`, `ConfigError`, `Paths`, `SCHEMA_VERSION`.

## Eventos

No aplica.

## Ciclo de vida

Sin estado.

## Concurrencia

No aplica.

## Errores

`ConfigError` distingue sintaxis, versión no admitida y valor inválido. Los de sintaxis incluyen línea y clave.

## Restricciones

Las claves desconocidas son errores. No se añade una opción hasta que haga algo.

## Pruebas

Unitarias. El archivo de ejemplo debe ser válido y coincidir con los valores predeterminados.

## Rendimiento

Se analiza el texto dos veces para dar mejores errores; solo ocurre al arrancar y recargar.

## Seguridad

El archivo es del usuario y no contiene secretos.

## Estado y limitaciones

Solo hay versión 1, sin migraciones. `log.level` requiere reiniciar. Los workspaces no admiten icono, fondo ni perfil hasta que exista quien los use.

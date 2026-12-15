# Seguridad

## Informar de una vulnerabilidad

No abras un issue público. Usa *Security → Report a vulnerability* en GitHub (hay que activarlo al publicar el repositorio). Solo recibe correcciones la última versión.

## Modelo de seguridad

| Aspecto | Garantía actual |
|---|---|
| Privilegios | Se ejecuta con los del usuario. Nunca pide elevación |
| Red | Ninguna conexión. Sin telemetría |
| Datos | No lee títulos de ventana ni contenido. El registro local contiene nombres de evento e identificadores |
| Teclado | Solo con los atajos activados. Cada tecla se compara con la tabla de atajos y se olvida: no se guarda, registra ni envía. Una prueba vigila el registro |
| IPC | Pipe con nombre, acceso solo para el usuario actual y SYSTEM, clientes remotos rechazados, tamaños y tiempos limitados |
| Otros procesos | Consulta su nombre y hora de inicio, mueve sus ventanas si el tiling está activo y las oculta al cambiar de workspace; no inyecta código ni lee memoria |
| Sistema | No cambia el registro de Windows, ni servicios, ni inicio automático |

Fuera del modelo: un atacante que ya ejecuta código como el mismo usuario puede controlar Rheo, igual que cualquier otro programa suyo.

## Compromisos para fases futuras

- Rheo seguirá respetando Ctrl+Alt+Supr, Win+L y los mecanismos de accesibilidad.
- Las actualizaciones irán firmadas.

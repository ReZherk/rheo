# Módulos

| Módulo | Propósito |
|---|---|
| [rheo-core](rheo-core.md) | Decidir, sin conocer Windows, qué hay en el escritorio y qué debe hacer Rheo con ello. |
| [rheo-layout](rheo-layout.md) | Repartir un área entre ventanas y encontrar la vecina en una dirección. |
| [rheo-input](rheo-input.md) | Decidir qué teclas forman un atajo y cuáles pasan intactas. |
| [rheo-config](rheo-config.md) | Definir qué se puede configurar y dónde están los archivos. |
| [rheo-render](rheo-render.md) | Describir lo que Rheo dibuja, sin dibujarlo. |
| [rheo-bar](rheo-bar.md) | Decidir qué muestra la barra y qué hace cada botón. |
| [rheo-dock](rheo-dock.md) | Decidir qué muestra el dock y qué hace cada icono. |
| [rheo-ipc](rheo-ipc.md) | Definir el contrato entre el motor y sus clientes. |
| [rheo-launcher](rheo-launcher.md) | Decidir qué muestra el lanzador y qué hace cada resultado. |
| [rheo-settings](rheo-settings.md) | Decidir qué muestra la ventana de ajustes y qué cambia cada control. |
| [rheo-shortcuts](rheo-shortcuts.md) | Decir con palabras qué hace cada atajo y componer la guía que los muestra. |
| [rheo-search](rheo-search.md) | Encontrar aplicaciones y comandos con lo que el usuario lleva escrito. |
| [rheo-recovery](rheo-recovery.md) | Que Rheo siempre pueda arrancar en un estado utilizable. |
| [rheo-windows](rheo-windows.md) | Ser el único punto de contacto con Win32, con una interfaz segura. |
| [rheo](rheo.md) | El motor residente: une los crates y mantiene el proceso vivo. |
| [rheo-setup](rheo-setup.md) | Instalar, actualizar y quitar Rheo para el usuario actual. |
| [rheoctl](rheoctl.md) | Controlar y diagnosticar Rheo desde la terminal. |

Cada documento sigue el mismo índice. La API detallada está en el código: `cargo doc --workspace --no-deps --open`.

Los módulos futuros no tienen documento hasta que exista su código; sus requisitos están en la [especificación](../SPECIFICATION.md).

# Principios de diseño

Cuando dos principios chocan, gana el que aparece antes.

1. **Reliability First.** La estabilidad está por encima de lo visual. Ningún fallo de Rheo deja al usuario sin ventanas o sin teclado.
2. **Fully Reversible.** Siempre se puede volver al escritorio original. Primero se escribe cómo deshacer; después se actúa.
3. **Privacy First.** No se recoge lo que no hace falta. Nada sale del equipo.
4. **Accessibility First.** Escalado, contraste, teclado y lector de pantalla desde el diseño.
5. **Native First.** APIs públicas y documentadas de Windows.
6. **Performance First.** Se mide, no se supone. Lo residente duerme cuando no hay nada que hacer.
7. **Event Driven.** Sin polling cuando existe un evento. Si hay que consultar, se justifica.
8. **Keyboard First.** Todo se puede hacer con el teclado.
9. **Zero Configuration.** Los valores predeterminados son una buena experiencia completa.
10. **Testable by Design.** Las decisiones viven en código puro; Windows queda en el borde.
11. **Modular by Design.** Un módulo nace cuando hay código que lo necesita, no antes.
12. **Minimal Dependencies.** Cada dependencia se justifica ([ADR 0014](adr/0014-politica-de-dependencias.md)).
13. **Consistency First.** Mismos nombres y comportamiento en barra, CLI, configuración y documentación.
14. **Documentation First / Agent Ready.** El repositorio basta para entender y continuar el proyecto.

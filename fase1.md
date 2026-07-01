# Contexto del Proyecto: Genri (Fase 1 - Core RISC-V)
Ya tenemos un prototipo básico de Genri. Ahora necesitamos implementar de forma sistemática el set de instrucciones base de RISC-V de 32 bits (RV32I), que consta de unas 40 instrucciones esenciales (aritméticas, lógicas, saltos y accesos a memoria).

### Estrategia de Git (Gitflow):
Antes de escribir código, debes inicializar el flujo de Gitflow si no está hecho (ramas `main` y `develop`). Toda esta característica se desarrollará en una rama llamada `feature/rv32i-core` que nacerá de `develop`.

---

# Tareas para Antigravity:

1. **Gestión de Ramas:**
   - Asegúrate de estar en la rama `develop`.
   - Crea y cambia a la rama de características: `git checkout -b feature/rv32i-core develop`.

2. **Código del Traductor (RV32I):**
   - Expande el parser actual de Genri para soportar el catálogo base de RV32I (instrucciones como `sub`, `and`, `or`, `xor`, `sll`, `srl`, `beq`, `bne`, `lw`, `sw`, etc.).
   - Implementa el mapeo de estas instrucciones hacia la arquitectura nativa anfitriona (actualmente x86_64 o ARM64 mediante `#ifdef` o condicionales limpios).

3. **TestSuite de Verificación:**
   - Crea un archivo de pruebas en ensamblador/binario simulación RISC-V que ejecute bucles, condicionales y operaciones lógicas complejas para validar que el traductor AOT genera el binario nativo correcto.

Por favor, haz commits limpios en la rama `feature/rv32i-core` conforme vayas completando bloques de instrucciones.

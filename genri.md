# Contexto del Proyecto: Distribución AOT basada en RISC-V Genérico

Estoy desarrollando un sistema de empaquetado y distribución de software universal y portátil inspirado en el concepto de AppImage, pero con independencia de la arquitectura de la CPU. 

El nombre del proyecto es Genri (Generic Risc), que es similar a "Henri" y parece un nombre pronunciable por humanos y fácil de recordar.

### Filosofía del sistema:
1. El software se distribuye en un único paquete ejecutable que contiene la lógica de la aplicación en **ensamblador/binario RISC-V genérico** (`app.riscv`) y un **mini-compilador/traductor** multiarquitectura interno.
2. Al ejecutarse por primera vez en la máquina del usuario, el paquete detecta la arquitectura local (ej. x86_64, ARM64), traduce el código RISC-V a código nativo de forma transparente (AOT - Ahead-Of-Time), lo guarda en una caché local (`~/.cache/mi_app/app.nativo`) y lo ejecuta.
3. En ejecuciones posteriores, detecta que el binario nativo ya existe y lo ejecuta instantáneamente a velocidad de nativa.

---

# Objetivo del Prompt
Quiero crear un prototipo funcional (Proof of Concept) simplificado de este entorno en **C** o **Rust** (elige el que consideres más eficiente para manipulación de binarios de bajo nivel).

### Requisitos específicos que debes generar:

1. **El Orquestador/Lanzador:** Un script o binario anfitrión que realice la comprobación de la caché, extraiga los recursos si es necesario, invoque al traductor y ejecute el binario final.
2. **El Mini-Traductor (PoC):** No necesitas implementar todo el set de instrucciones de RISC-V. Diseña un parser básico que sea capaz de leer un archivo binario o de texto simulación de RISC-V y traducir de forma estática las siguientes 3 instrucciones básicas a la arquitectura anfitriona actual (usa condicionales de compilación `#ifdef` o flags según detectes si la máquina es x86_64 o ARM64):
   - `li` (Load Immediate / Cargar constante en registro)
   - `add` (Sumar registros)
   - `ret` (Retorno de función)

3. **Ejemplo de prueba:** Proporcióname un mini código de ejemplo en RISC-V que use estas 3 instrucciones (por ejemplo, una suma de dos números fijados en duro) para poder testear todo el flujo del instalador transparente.

Por favor, estructura el código de manera limpia, explicando cómo empaquetar el binario RISC-V dentro del ejecutable principal para que la experiencia del usuario sea "un solo clic y listo

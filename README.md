# 🚀 Genri: Entorno de Distribución AOT basado en RISC-V Genérico (Rama: feature/rv32i-core)

[![Rust](https://img.shields.io/badge/Rust-1.75%2B-orange.svg?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Linux-blue.svg?style=for-the-badge&logo=linux)](https://kernel.org)
[![Architecture](https://img.shields.io/badge/Host_Archs-x86__64%20%7C%20AArch64%20(ARM64)-cyan.svg?style=for-the-badge)]()
[![License](https://img.shields.io/badge/License-MIT-green.svg?style=for-the-badge)](LICENSE)

**Genri** (Generic RISC) es una Proof of Concept (PoC) funcional de un sistema de empaquetado y distribución de software portátil e independiente de la CPU. Esta rama (`feature/rv32i-core`) implementa la **Fase 1: Set de Instrucciones RV32I Core**, ofreciendo un traductor AOT completo de dos pasadas para saltos/ramas condicionales, operaciones lógicas complejas y accesos a memoria estructurados.

---

## 💡 Filosofía de Funcionamiento

El ecosistema de distribución tradicional requiere compilar múltiples binarios para cada arquitectura o distribuir scripts lentos interpretados. **Genri** soluciona esto mediante un flujo transparente en tres fases:

```mermaid
flowchart TD
    A[Usuario ejecuta ./genri] --> B{¿Está en caché ~/.cache/genri/app.native?}
    B -- Sí (Ruta rápida) --> C[Ejecución instantánea a velocidad nativa]
    B -- No (Ruta lenta) --> D[Detectar CPU Host: x86_64 / AArch64]
    D --> E[Extraer app.riscv embebido]
    E --> F[Traducir RISC-V a código máquina nativo AOT]
    F --> G[Generar estructura ELF64 ejecutable sin compiladores externos]
    G --> H[Guardar en caché y marcar como ejecutable]
    H --> C
```

1. **Paquete Único Portátil:** El software se distribuye en un único ejecutable universal (`genri`) que contiene la lógica de la aplicación en ensamblador RISC-V genérico simulación (`app.riscv`) junto con un mini-compilador/traductor multiarquitectura interno.
2. **Traducción AOT Transparente:** En la primera ejecución en la máquina del usuario, el motor detecta la CPU del host, compila el código RISC-V estáticamente a instrucciones máquina del host, genera un archivo ejecutable **ELF64 nativo** y lo almacena en `~/.cache/genri/app.native`.
3. **Velocidad Nativa:** En las siguientes ejecuciones, se evita la traducción y se ejecuta directamente el binario compilado de la caché a velocidad de silicio puro.

---

## 🛠️ Especificaciones Técnicas de la Fase 1 (RV32I Core)

El compilador AOT interno de Genri ha sido expandido para dar soporte a un subconjunto rico del estándar **RV32I**:

### 1. Catálogo Completo de Instrucciones RV32I Core
* **Aritméticas y Lógicas (Registro-Registro):** `add`, `sub`, `and`, `or`, `xor`, `sll` (Shift Left Logical), `srl` (Shift Right Logical), `sra` (Shift Right Arithmetic), `slt` (Set Less Than), `sltu` (Set Less Than Unsigned).
* **Aritméticas y Lógicas (Registro-Inmediato):** `addi`, `andi`, `ori`, `xori`, `slli`, `srli`, `srai`, `slti`, `sltiu`.
* **Carga de Immediatos Superiores:** `lui` (Load Upper Immediate), `auipc` (Add Upper Immediate to PC).
* **Saltos y Control de Flujo:** 
  * `jal` (Jump and Link) y `j` (Pseudo-jump).
  * `jalr` (Jump and Link Register) para retornos y saltos indirectos.
  * Ramas condicionales completas: `beq`, `bne`, `blt`, `bge`, `bltu`, `bgeu`.
* **Memoria Pila / Heap:** `lw` (Load Word) y `sw` (Store Word) para transferencias de datos con desplazamiento inmediato.
* **Instrucciones Pseudo / Helpers:** `li` (Load Immediate), `mv` (Move), `ret` (Return/Exit).

### 2. Mapeo de Registros sin Bytes SIB (x86_64)
Para optimizar el tamaño de las instrucciones y la complejidad en la traducción de memoria (`lw`/`sw`) en x86_64, Genri utiliza una configuración exclusiva de 14 registros físicos que evita los bytes SIB (Scale-Index-Base) excluyendo los índices de registros `4` (`rsp`) y `12` (`r12`):
* `x0` (zero) $\rightarrow$ `rbp` (5) (inicializado a 0 en la entrada)
* `x1` (ra) $\rightarrow$ `r11` (11)
* `x2` (sp) $\rightarrow$ `r15` (15) (inicializado con el puntero de pila del host `rsp`)
* `x5`/`x6`/`x7` (t0-t2) $\rightarrow$ `rbx` (3) / `r13` (13) / `r14` (14)
* `x10`-`x17` (a0-a7) $\rightarrow$ `rax` (0), `rcx` (1), `rdx` (2), `rsi` (6), `rdi` (7), `r8` (8), `r9` (9), `r10` (10)

> [!IMPORTANT]
> El registro `x0` (zero) se comporta estrictamente como solo lectura. Cualquier escritura es ignorada y las lecturas retornan `0`.

### 3. Compilador AOT de Dos Pasadas (`Patches`)
Dado que los saltos en x86_64 (`jmp`/`jcc`) y ARM64 (`b`/`b.cond`) se codifican con desplazamientos relativos respecto a la instrucción actual nativa, Genri implementa un compilador de dos pasadas:
1. **Primera pasada:** Traduce instrucciones generando offsets dummy `0` para los destinos de saltos y almacena la información de parcheado en un vector de metadatos `Patch`.
2. **Segunda pasada:** Resuelve y parchea los desplazamientos relativos definitivos una vez conocidas las posiciones nativas de todas las etiquetas del programa.

---

## 🖥️ Interfaz Gráfica Integrada (Chromium App Mode)

Genri incluye un panel visual de administración y testing en tiempo real:

* **Editor RISC-V:** Escribe programas RISC-V estructurados sobre el lienzo.
* **Consola de Compilación:** Observa en tiempo real los bytes nativos generados y la duración en microsegundos de la traducción.
* **Presets de Prueba:** Incorpora el nuevo preset de prueba **Loop Example** que calcula la suma triangular de 1 a 10 dando 55.

---

## 🚀 Guía de Uso y Comandos

### Requisitos previos
* **Linux** de 64 bits (x86_64 o ARM64).
* **Rust/Cargo** (versión 1.75 o superior).
* **Chromium** (requerido para ejecutar el modo gráfico).

### Compilación del Proyecto
```bash
cargo build --release
```
El binario resultante se ubicará en `target/release/genri`.

---

### Modos de Operación

#### 1. Modo Lanzador / Orquestador (Por defecto)
Ejecuta la lógica del programa `app.riscv` embebido (realiza la operación triangular por defecto y retorna):
```bash
./target/release/genri
echo $?
```

#### 2. Modo GUI (Panel Interactivo)
Inicia el servidor API local y levanta la aplicación gráfica de escritorio:
```bash
./target/release/genri gui
```

#### 3. Modo Compilador AOT Estático (`compile`)
Traduce cualquier archivo de código RISC-V de forma explícita a un binario ELF64 ejecutable e independiente:
```bash
# Para tu arquitectura actual:
./target/release/genri compile mi_codigo.riscv -o mi_programa_nativo

# Compilación cruzada para otra arquitectura:
./target/release/genri compile mi_codigo.riscv -o mi_programa_arm64 --target aarch64
```

#### 4. Modo Ejecución al Vuelo (`run`)
Compila y corre un archivo RISC-V en una ubicación temporal de forma rápida:
```bash
./target/release/genri run mi_codigo.riscv
echo $?
```

#### 5. Limpieza de Caché (`clean`)
Limpia los binarios temporales y almacenados en caché del sistema:
```bash
./target/release/genri clean
```

---

## 🧪 Ejecutando la Suite de Verificación (`rv32i_test.riscv`)

Se incluye un archivo de pruebas integrado diseñado para validar la integridad del traductor frente a bucles, desplazamientos, stack frame y comparaciones:

```bash
./target/release/genri run rv32i_test.riscv
echo "Exit code: $?"
```

> [!TIP]
> **Resultado Esperado:** El exit code debe ser exactamente **`167`**. Esto verifica:
> * La suma triangular de 10 (`55`).
> * La operación de shift lógico a la izquierda `3 << 2` (`12`).
> * La manipulación de memoria pila `sw`/`lw` con offset (`99`).
> * El condicional `slt` comprobando si `10 < 20` (`1`).
> * `55 + 12 + 99 + 1 = 167`.

---

## 📄 Licencia
Este proyecto es software libre de código abierto distribuido bajo la licencia **MIT**.

# 🚀 Genri: Entorno de Distribución AOT basado en RISC-V Genérico

[![Rust](https://img.shields.io/badge/Rust-1.75%2B-orange.svg?style=for-the-badge&logo=rust)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Linux-blue.svg?style=for-the-badge&logo=linux)](https://kernel.org)
[![Architecture](https://img.shields.io/badge/Host_Archs-x86__64%20%7C%20AArch64%20(ARM64)-cyan.svg?style=for-the-badge)]()
[![License](https://img.shields.io/badge/License-MIT-green.svg?style=for-the-badge)](LICENSE)

**Genri** (Generic RISC) es una Proof of Concept (PoC) funcional de un sistema de empaquetado y distribución de software portátil e independiente de la CPU. Está inspirado en la filosofía de **AppImage**, pero va un paso más allá al resolver la dependencia de la arquitectura de la CPU (x86_64, ARM64, etc.) mediante traducción dinámica **Ahead-Of-Time (AOT)**.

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

## 🛠️ Especificaciones Técnicas (Bajo el Capó)

El compilador AOT interno está desarrollado desde cero en **Rust** sin dependencias externas:

### 1. Instrucciones RISC-V Soportadas en el Parser
* `li rd, imm` (Load Immediate): Carga una constante numérica (soporta decimal, hexadecimal, binario y octal) en el registro destino.
* `add rd, rs1, rs2`: Suma los registros `rs1` y `rs2` y escribe en `rd`.
* `ret`: Concluye la ejecución enviando el valor del registro de retorno `a0` (o `x10`) como código de salida del proceso (`sys_exit`).
* *Nota arquitectónica:* El registro `x0` está implementado correctamente como **solo lectura y cableado a cero**. Las escrituras a `x0` se ignoran (no-op) y las lecturas siempre devuelven `0`.

### 2. Generación Directa de ELF64 (Sin GCC/Clang en Runtime)
A diferencia de otros compiladores sencillos que generan código C intermedio y requieren llamar a GCC, el motor de traducción de Genri **escribe directamente los bytes binarios estructurados de un encabezado ELF64** a nivel de disco:
* Genera la cabecera ELF (`Elf64_Ehdr`) y una cabecera de programa (`Elf64_Phdr`) con un segmento de carga `PT_LOAD` con permisos de Lectura y Ejecución (`RX`).
* Ensambla dinámicamente las instrucciones de máquina para la arquitectura destino en el segmento de código:
  * **x86_64:** Mapea registros RISC-V a registros físicos x86 (`rax`, `rcx`, `rdx`, etc.), usa la instrucción `mov` para `li`, `add` para sumas y finaliza invocando la syscall `sys_exit` (syscall 60).
  * **AArch64 (ARM64):** Mapea registros a `x0`-`x30` y utiliza `movz` para `li`, `add` nativo para sumas y finaliza con la llamada del supervisor `svc 0` utilizando la syscall `sys_exit` (syscall 93 en Linux ARM64).

---

## 🖥️ Interfaz Gráfica Integrada (Chromium App Mode)

Genri incluye un panel visual de administración y testing que se ejecuta localmente mediante **Chromium en modo aplicación** (`--app`).

* **Editor RISC-V:** Escribe tus propios programas RISC-V al vuelo en la UI.
* **Consola de Compilación:** Observa en tiempo real los bytes generados y la duración en microsegundos del motor AOT.
* **Presets de Prueba:** Carga ejemplos preconfigurados (sumas simples, matemáticas con múltiples registros, pruebas del registro `x0`).
* **Visualizador de Caché:** Monitorea el estado y tamaño del binario nativo compilado en tu disco local.

---

## 🚀 Guía de Uso y Comandos

### Requisitos previos
* **Linux** de 64 bits (x86_64 o ARM64).
* **Rust/Cargo** (para compilar el proyecto).
* **Chromium** (opcional, requerido únicamente para el modo GUI).

### Clonación y Compilación
```bash
git clone https://github.com/tu-usuario/genri.git
cd genri
cargo build --release
```

El binario ejecutable final se genera en: `target/release/genri`.

---

### Modos de Operación

#### 1. Modo Lanzador / Orquestador (Por defecto)
Ejecuta la lógica del programa `app.riscv` embebido por defecto (realiza la operación `15 + 27` y retorna `42`):
```bash
./target/release/genri
# Para verificar el resultado del retorno del binario compilado AOT:
echo $?
# Output esperado: 42
```

#### 2. Modo GUI (Panel Interactivo en Chromium)
Inicia el servidor API de Genri en un puerto libre aleatorio y abre la aplicación gráfica de escritorio:
```bash
./target/release/genri gui
```

#### 3. Modo Compilador AOT Estático (`compile`)
Traduce cualquier archivo de código RISC-V de forma explícita a un binario ELF64 ejecutable e independiente en tu host local o mediante compilación cruzada:
```bash
# Compilación para el host actual
./target/release/genri compile app.riscv -o mi_programa_nativo

# Compilación cruzada para otra arquitectura
./target/release/genri compile app.riscv -o mi_programa_arm64 --target aarch64
```
Ejecuta directamente el binario compilado nativo:
```bash
./mi_programa_nativo
echo $?
# Output esperado: 42
```

#### 4. Modo Ejecución al Vuelo (`run`)
Compila y corre un archivo RISC-V en una ubicación temporal sin guardarlo en la caché a largo plazo:
```bash
./target/release/genri run test_math.riscv
echo $?
# Output esperado: 60
```

#### 5. Limpieza de Caché (`clean`)
Borra los ejecutables intermedios compilados:
```bash
./target/release/genri clean
```

---

## 📂 Estructura del Código
* [src/main.rs](file:///home/carlos/PARA/01Proyectos/genri/src/main.rs): Motor AOT, compilador dinámico x86_64/ARM64, generador de ELF64 y servidor API.
* [src/ui.html](file:///home/carlos/PARA/01Proyectos/genri/src/ui.html): Interfaz SPA premium con estilos interactivos y visualizadores de logs.
* [app.riscv](file:///home/carlos/PARA/01Proyectos/genri/app.riscv): Programa RISC-V embebido inicial.
* [test_math.riscv](file:///home/carlos/PARA/01Proyectos/genri/test_math.riscv) y [test_zero.riscv](file:///home/carlos/PARA/01Proyectos/genri/test_zero.riscv): Casos de prueba unitarios para validación de registros y operaciones aritméticas.

---

## 📄 Licencia
Este proyecto es software de código abierto distribuido bajo la licencia **MIT**. Consulta el archivo `LICENSE` para obtener más detalles.

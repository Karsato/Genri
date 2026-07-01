use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{self, Command};

/// Representation of the supported RISC-V instructions in our PoC.
#[derive(Debug, Clone)]
enum Instruction {
    /// Load Immediate: li rd, imm
    Li { rd: u8, imm: i32 },
    /// Add: add rd, rs1, rs2
    Add { rd: u8, rs1: u8, rs2: u8 },
    /// Return: ret
    Ret,
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Determine mode of operation
    if args.len() > 1 && args[1] == "compile" {
        run_compiler_mode(&args);
    } else if args.len() > 1 && args[1] == "clean" {
        run_clean_mode();
    } else if args.len() > 1 && args[1] == "run" {
        run_temp_mode(&args);
    } else if args.len() > 1 && args[1] == "gui" {
        run_gui_mode();
    } else if args.len() > 1 && (args[1] == "-h" || args[1] == "--help" || args[1] == "help") {
        print_usage();
    } else {
        // Orchestrator/Launcher mode: transparently run the embedded app.riscv
        run_launcher_mode();
    }
}

fn print_usage() {
    println!("Genri (Generic Risc): AOT-based universal executable package runner & translator.");
    println!("\nUsage:");
    println!("  ./genri                      Run the embedded app.riscv transparently");
    println!("  ./genri run <file.riscv>     Compile and run a specific RISC-V source file");
    println!("  ./genri compile <file.riscv> -o <output> [--target <arch>]");
    println!("                               Compile a RISC-V source file to a native ELF binary");
    println!("  ./genri clean                Clear the execution cache");
    println!("  ./genri gui                  Open a graphical user interface in Chromium");
    println!("  ./genri help                 Show this help message");
    println!("\nSupported architectures: x86_64, aarch64");
    println!("Supported instructions: li, add, ret");
}

/// Clears the Genri local cache directory.
fn run_clean_mode() {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = Path::new(&home).join(".cache").join("genri");
    if cache_dir.exists() {
        println!("[Genri] 🧹 Clearing cache folder: {:?}", cache_dir);
        if let Err(e) = fs::remove_dir_all(&cache_dir) {
            eprintln!("[Genri] ❌ Failed to clear cache: {}", e);
            process::exit(1);
        }
        println!("[Genri] ✨ Cache cleared successfully!");
    } else {
        println!("[Genri] Cache is already empty.");
    }
}

/// Compiles a user-supplied RISC-V file and runs it immediately.
fn run_temp_mode(args: &[String]) {
    if args.len() < 3 {
        eprintln!("[Genri] ❌ Error: Missing input file. Usage: genri run <file.riscv>");
        process::exit(1);
    }
    let input_path = &args[2];
    let temp_output = Path::new(&env::temp_dir()).join("genri_temp_bin");

    println!("[Genri] 🛠️  Compiling {}...", input_path);
    if let Err(e) = compile_file_to_elf(input_path, temp_output.to_str().unwrap(), None) {
        eprintln!("[Genri] ❌ Compilation failed: {}", e);
        process::exit(1);
    }

    println!("[Genri] 🏃 Executing temporary binary...");
    execute_binary(&temp_output);
}

/// Compiles a user-supplied RISC-V file to a native binary.
fn run_compiler_mode(args: &[String]) {
    // Expected format: compile <file.riscv> -o <output> [--target <arch>]
    if args.len() < 5 || args[3] != "-o" {
        eprintln!("[Genri] ❌ Error: Invalid compiler arguments.");
        eprintln!("Usage: genri compile <file.riscv> -o <output> [--target <x86_64|aarch64>]");
        process::exit(1);
    }

    let input_path = &args[2];
    let output_path = &args[4];
    
    let mut target = None;
    if args.len() > 6 && args[5] == "--target" {
        target = Some(args[6].as_str());
    }

    match compile_file_to_elf(input_path, output_path, target) {
        Ok(t) => {
            println!("[Genri] 🎉 Compilation successful!");
            println!("[Genri] 📂 Output: {} (Architecture: {})", output_path, t);
        }
        Err(e) => {
            eprintln!("[Genri] ❌ Compilation failed: {}", e);
            process::exit(1);
        }
    }
}

/// Orchestrator mode: checks the cache, extracts/translates the embedded RISC-V code, and runs it.
fn run_launcher_mode() {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = Path::new(&home).join(".cache").join("genri");
    let cached_bin = cache_dir.join("app.native");

    if cached_bin.exists() {
        // Fast path: cached binary exists, execute directly
        execute_binary(&cached_bin);
    } else {
        // Slow path: translate first, then cache and run
        println!("[Genri] 🚀 First time execution detected. Preparing transparent translation...");

        // Ensure cache directory exists
        if let Err(e) = fs::create_dir_all(&cache_dir) {
            eprintln!("[Genri] ❌ Failed to create cache directory {:?}: {}", cache_dir, e);
            process::exit(1);
        }

        // Embedded RISC-V source code
        let embedded_src = include_str!("../app.riscv");
        let host_arch = env::consts::ARCH;

        println!("[Genri] 🔍 Local architecture detected: {}", host_arch);
        println!("[Genri] ⚙️  Translating embedded RISC-V source code AOT...");

        let instructions = match parse_riscv_source(embedded_src) {
            Ok(insts) => insts,
            Err(e) => {
                eprintln!("[Genri] ❌ Failed to parse embedded RISC-V code: {}", e);
                process::exit(1);
            }
        };

        let target_arch = match host_arch {
            "x86_64" => "x86_64",
            "aarch64" => "aarch64",
            _ => {
                eprintln!(
                    "[Genri] ❌ Architecture '{}' is not supported directly for native execution.",
                    host_arch
                );
                process::exit(1);
            }
        };

        let native_code = match target_arch {
            "x86_64" => translate_to_x86(&instructions),
            "aarch64" => translate_to_arm64(&instructions),
            _ => unreachable!(),
        };

        let elf_bytes = match generate_elf(target_arch, &native_code) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("[Genri] ❌ ELF Generation failed: {}", e);
                process::exit(1);
            }
        };

        // Write to cache
        if let Err(e) = fs::write(&cached_bin, elf_bytes) {
            eprintln!("[Genri] ❌ Failed to write native binary to cache: {}", e);
            process::exit(1);
        }

        // Make executable
        if let Err(e) = fs::set_permissions(&cached_bin, fs::Permissions::from_mode(0o755)) {
            eprintln!("[Genri] ❌ Failed to set execution permissions: {}", e);
            process::exit(1);
        }

        println!("[Genri] ✨ Translation complete. Saved to cache: {:?}", cached_bin);
        println!("[Genri] 🏃 Executing native binary...");
        execute_binary(&cached_bin);
    }
}

/// Executes a native binary, forwarding arguments and the exit status.
fn execute_binary(path: &Path) {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut child = match Command::new(path).args(&args).spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("[Genri] ❌ Failed to run native binary: {}", e);
            process::exit(1);
        }
    };

    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[Genri] ❌ Error waiting for process execution: {}", e);
            process::exit(1);
        }
    };

    // Forward the exit status code of the native binary back to the parent shell
    let code = status.code().unwrap_or(0);
    process::exit(code);
}

/// Compiles a RISC-V source file to a native ELF binary.
fn compile_file_to_elf(input_path: &str, output_path: &str, target_arch: Option<&str>) -> Result<String, String> {
    let src = fs::read_to_string(input_path)
        .map_err(|e| format!("Failed to read input file '{}': {}", input_path, e))?;

    let instructions = parse_riscv_source(&src)?;

    // Determine target architecture
    let target = match target_arch {
        Some(t) => {
            if t != "x86_64" && t != "aarch64" {
                return Err(format!("Unsupported target architecture '{}'. Use x86_64 or aarch64", t));
            }
            t
        }
        None => env::consts::ARCH,
    };

    let native_code = match target {
        "x86_64" => translate_to_x86(&instructions),
        "aarch64" => translate_to_arm64(&instructions),
        other => return Err(format!("Host architecture '{}' is not supported. Use --target to select x86_64 or aarch64", other)),
    };

    let elf_bytes = generate_elf(target, &native_code)?;

    fs::write(output_path, elf_bytes)
        .map_err(|e| format!("Failed to write output file '{}': {}", output_path, e))?;

    fs::set_permissions(output_path, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("Failed to set executable permissions on '{}': {}", output_path, e))?;

    Ok(target.to_string())
}

/// Parses RISC-V text simulation file.
fn parse_riscv_source(src: &str) -> Result<Vec<Instruction>, String> {
    let mut instructions = Vec::new();

    for (line_idx, raw_line) in src.lines().enumerate() {
        let line_num = line_idx + 1;
        
        // Remove comments
        let mut line = raw_line;
        if let Some(idx) = raw_line.find('#') {
            line = &raw_line[..idx];
        }
        if let Some(idx) = line.find(';') {
            line = &line[..idx];
        }

        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        // Clean instruction line (replace commas with spaces for parsing)
        let clean_line = line.replace(",", " ");
        let tokens: Vec<&str> = clean_line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let op = tokens[0].to_lowercase();
        match op.as_str() {
            "li" => {
                if tokens.len() < 3 {
                    return Err(format!("Line {}: Invalid li instruction. Expected 'li rd, imm'", line_num));
                }
                let rd = parse_reg(tokens[1]).map_err(|e| format!("Line {}: {}", line_num, e))?;
                let imm = parse_imm(tokens[2]).map_err(|e| format!("Line {}: {}", line_num, e))?;
                instructions.push(Instruction::Li { rd, imm });
            }
            "add" => {
                if tokens.len() < 4 {
                    return Err(format!("Line {}: Invalid add instruction. Expected 'add rd, rs1, rs2'", line_num));
                }
                let rd = parse_reg(tokens[1]).map_err(|e| format!("Line {}: {}", line_num, e))?;
                let rs1 = parse_reg(tokens[2]).map_err(|e| format!("Line {}: {}", line_num, e))?;
                let rs2 = parse_reg(tokens[3]).map_err(|e| format!("Line {}: {}", line_num, e))?;
                instructions.push(Instruction::Add { rd, rs1, rs2 });
            }
            "ret" => {
                instructions.push(Instruction::Ret);
            }
            _ => {
                return Err(format!("Line {}: Unsupported instruction '{}'", line_num, op));
            }
        }
    }

    Ok(instructions)
}

/// Parses RISC-V register names.
fn parse_reg(s: &str) -> Result<u8, String> {
    let s = s.trim().to_lowercase();
    match s.as_str() {
        "zero" | "x0" => Ok(0),
        "ra" | "x1" => Ok(1),
        "sp" | "x2" => Ok(2),
        "gp" | "x3" => Ok(3),
        "tp" | "x4" => Ok(4),
        "t0" | "x5" => Ok(5),
        "t1" | "x6" => Ok(6),
        "t2" | "x7" => Ok(7),
        "s0" | "fp" | "x8" => Ok(8),
        "s1" | "x9" => Ok(9),
        "a0" | "x10" => Ok(10),
        "a1" | "x11" => Ok(11),
        "a2" | "x12" => Ok(12),
        "a3" | "x13" => Ok(13),
        "a4" | "x14" => Ok(14),
        "a5" | "x15" => Ok(15),
        "a6" | "x16" => Ok(16),
        "a7" | "x17" => Ok(17),
        "s2" | "x18" => Ok(18),
        "s3" | "x19" => Ok(19),
        "s4" | "x20" => Ok(20),
        "s5" | "x21" => Ok(21),
        "s6" | "x22" => Ok(22),
        "s7" | "x23" => Ok(23),
        "s8" | "x24" => Ok(24),
        "s9" | "x25" => Ok(25),
        "s10" | "x26" => Ok(26),
        "s11" | "x27" => Ok(27),
        "t3" | "x28" => Ok(28),
        "t4" | "x29" => Ok(29),
        "t5" | "x30" => Ok(30),
        "t6" | "x31" => Ok(31),
        _ => {
            if s.starts_with('x') {
                if let Ok(num) = s[1..].parse::<u8>() {
                    if num < 32 {
                        return Ok(num);
                    }
                }
            }
            Err(format!("Invalid register name: '{}'", s))
        }
    }
}

/// Parses number immediates supporting decimal, hex, binary, and octal.
fn parse_imm(s: &str) -> Result<i32, String> {
    let s = s.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        i32::from_str_radix(&s[2..], 16).map_err(|e| format!("Invalid hex immediate '{}': {}", s, e))
    } else if s.starts_with("0b") || s.starts_with("0B") {
        i32::from_str_radix(&s[2..], 2).map_err(|e| format!("Invalid binary immediate '{}': {}", s, e))
    } else if s.starts_with('0') && s.len() > 1 {
        i32::from_str_radix(&s[1..], 8).map_err(|e| format!("Invalid octal immediate '{}': {}", s, e))
    } else {
        s.parse::<i32>().map_err(|e| format!("Invalid decimal immediate '{}': {}", s, e))
    }
}

/// Maps a RISC-V register (0..31) to an x86_64 register code (0..15).
fn map_reg_to_x86(r: u8) -> u8 {
    match r {
        10 => 0,  // a0 -> rax
        11 => 1,  // a1 -> rcx
        12 => 2,  // a2 -> rdx
        13 => 6,  // a3 -> rsi
        14 => 7,  // a4 -> rdi
        15 => 8,  // a5 -> r8
        16 => 9,  // a6 -> r9
        17 => 10, // a7 -> r10
        18 => 11, // s2 -> r11
        19 => 12, // s3 -> r12
        20 => 13, // s4 -> r13
        21 => 14, // s5 -> r14
        22 => 15, // s6 -> r15
        23 => 3,  // s7 -> rbx
        0 => 5,   // x0 -> rbp (keep rbp initialized to 0)
        _ => 5,   // default to rbp
    }
}

/// Maps a RISC-V register (0..31) to an ARM64 register code (0..31).
fn map_reg_to_arm64(r: u8) -> u8 {
    match r {
        10 => 0,  // a0 -> x0
        11 => 1,  // a1 -> x1
        12 => 2,  // a2 -> x2
        13 => 3,  // a3 -> x3
        14 => 4,  // a4 -> x4
        15 => 5,  // a5 -> x5
        16 => 6,  // a6 -> x6
        17 => 7,  // a7 -> x7
        18 => 8,  // s2 -> x8
        19 => 9,  // s3 -> x9
        20 => 10, // s4 -> x10
        21 => 11, // s5 -> x11
        22 => 12, // s6 -> x12
        23 => 13, // s7 -> x13
        0 => 31,  // x0 -> xzr
        _ => 31,  // default to zero register xzr
    }
}

/// Translates a vector of parsed RISC-V instructions into x86_64 machine code bytes.
fn translate_to_x86(instructions: &[Instruction]) -> Vec<u8> {
    let mut code = Vec::new();

    // 1. Initialize our designated zero register (rbp, index 5) to 0:
    // xor rbp, rbp -> 48 31 ed
    code.extend_from_slice(&[0x48, 0x31, 0xed]);

    for inst in instructions {
        match inst {
            Instruction::Li { rd, imm } => {
                if *rd == 0 {
                    continue; // Writes to zero register are no-op
                }
                let reg = map_reg_to_x86(*rd);
                if reg < 8 {
                    // REX.W + C7 + C0/reg + imm32
                    code.push(0x48);
                    code.push(0xc7);
                    code.push(0xc0 + reg);
                } else {
                    // REX.WB (0x49) + C7 + C0/(reg-8) + imm32
                    code.push(0x49);
                    code.push(0xc7);
                    code.push(0xc0 + (reg - 8));
                }
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Add { rd, rs1, rs2 } => {
                if *rd == 0 {
                    continue; // Writes to zero register are no-op
                }
                let reg_rd = map_reg_to_x86(*rd);
                let reg_rs1 = map_reg_to_x86(*rs1);
                let reg_rs2 = map_reg_to_x86(*rs2);

                // For rd = rs1 + rs2:
                // First, mov reg_rd, reg_rs1
                let rex_mov = 0x48 | (if reg_rs1 >= 8 { 0x04 } else { 0 }) | (if reg_rd >= 8 { 0x01 } else { 0 });
                let modrm_mov = 0xc0 + (reg_rs1 % 8) * 8 + (reg_rd % 8);
                code.push(rex_mov);
                code.push(0x89);
                code.push(modrm_mov);

                // Second, add reg_rd, reg_rs2
                let rex_add = 0x48 | (if reg_rs2 >= 8 { 0x04 } else { 0 }) | (if reg_rd >= 8 { 0x01 } else { 0 });
                let modrm_add = 0xc0 + (reg_rs2 % 8) * 8 + (reg_rd % 8);
                code.push(rex_add);
                code.push(0x01);
                code.push(modrm_add);
            }
            Instruction::Ret => {
                // Exit syscall using return value stored in register a0 (rax)
                // mov rdi, rax
                code.extend_from_slice(&[0x48, 0x89, 0xc7]);
                // mov eax, 60 (sys_exit)
                code.extend_from_slice(&[0xb8, 0x3c, 0x00, 0x00, 0x00]);
                // syscall
                code.extend_from_slice(&[0x0f, 0x05]);
            }
        }
    }

    // Safeguard: Always add a final sys_exit syscall at the end of the code stream
    // mov rdi, rax
    code.extend_from_slice(&[0x48, 0x89, 0xc7]);
    // mov eax, 60
    code.extend_from_slice(&[0xb8, 0x3c, 0x00, 0x00, 0x00]);
    // syscall
    code.extend_from_slice(&[0x0f, 0x05]);

    code
}

/// Translates a vector of parsed RISC-V instructions into ARM64/AArch64 machine code bytes.
fn translate_to_arm64(instructions: &[Instruction]) -> Vec<u8> {
    let mut code = Vec::new();

    for inst in instructions {
        match inst {
            Instruction::Li { rd, imm } => {
                let reg = map_reg_to_arm64(*rd);
                let imm16 = (*imm & 0xffff) as u32;
                // movz reg, imm16
                let inst_word = 0xd2800000 | (imm16 << 5) | (reg as u32);
                code.extend_from_slice(&inst_word.to_le_bytes());
            }
            Instruction::Add { rd, rs1, rs2 } => {
                let reg_rd = map_reg_to_arm64(*rd) as u32;
                let reg_rs1 = map_reg_to_arm64(*rs1) as u32;
                let reg_rs2 = map_reg_to_arm64(*rs2) as u32;
                // add reg_rd, reg_rs1, reg_rs2
                let inst_word = 0x8b000000 | (reg_rs2 << 16) | (reg_rs1 << 5) | reg_rd;
                code.extend_from_slice(&inst_word.to_le_bytes());
            }
            Instruction::Ret => {
                // Exit syscall:
                // mov x8, 93 (sys_exit syscall number in ARM64)
                let mov_x8_93: u32 = 0xd2800000 | (93 << 5) | 8; // 0xd2800b98
                code.extend_from_slice(&mov_x8_93.to_le_bytes());
                // svc 0 (supervisor call)
                code.extend_from_slice(&0xd4000001u32.to_le_bytes());
            }
        }
    }

    // Safeguard exit syscall
    // mov x8, 93
    let mov_x8_93: u32 = 0xd2800000 | (93 << 5) | 8;
    code.extend_from_slice(&mov_x8_93.to_le_bytes());
    // svc 0
    code.extend_from_slice(&0xd4000001u32.to_le_bytes());

    code
}

/// Generates a valid ELF executable format wrapping the native instruction code.
fn generate_elf(arch: &str, code: &[u8]) -> Result<Vec<u8>, String> {
    let mut elf = Vec::new();
    let code_len = code.len() as u64;
    let total_size = 120 + code_len; // 64 (ELF Header) + 56 (Program Header) = 120

    // --- ELF Header (64 bytes) ---
    // 0x00: Magic
    elf.extend_from_slice(&[0x7f, 0x45, 0x4c, 0x46]); // \x7fELF
    elf.push(0x02); // Class: 64-bit
    elf.push(0x01); // Data: little-endian
    elf.push(0x01); // Version: 1
    elf.push(0x00); // OS/ABI: System V
    elf.extend_from_slice(&[0x00; 8]); // ABI Version & Padding

    // 0x10: Type and Machine
    elf.extend_from_slice(&[0x02, 0x00]); // Type: ET_EXEC (Executable)
    match arch {
        "x86_64" => {
            elf.extend_from_slice(&[0x3e, 0x00]); // Machine: EM_X86_64 (0x3e)
        }
        "aarch64" => {
            elf.extend_from_slice(&[0xb7, 0x00]); // Machine: EM_AARCH64 (0xb7)
        }
        _ => return Err(format!("Unsupported architecture for ELF generation: {}", arch)),
    }

    // 0x14: Version
    elf.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]); // Version: 1
    
    // 0x18: Entry point virtual address (0x400078)
    elf.extend_from_slice(&0x400078u64.to_le_bytes());

    // 0x20: Program header table offset (64)
    elf.extend_from_slice(&64u64.to_le_bytes());

    // 0x28: Section header table offset (0)
    elf.extend_from_slice(&0u64.to_le_bytes());

    // 0x30: Flags
    elf.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]);

    // 0x34: ELF header size (64 bytes)
    elf.extend_from_slice(&64u16.to_le_bytes());

    // 0x36: Program header table entry size (56 bytes)
    elf.extend_from_slice(&56u16.to_le_bytes());

    // 0x38: Program header table entry count (1)
    elf.extend_from_slice(&1u16.to_le_bytes());

    // 0x3a: Section header table entry size (0)
    elf.extend_from_slice(&0u16.to_le_bytes());

    // 0x3c: Section header table entry count (0)
    elf.extend_from_slice(&0u16.to_le_bytes());

    // 0x3e: Section header string table index (0)
    elf.extend_from_slice(&0u16.to_le_bytes());

    // --- Program Header (56 bytes, starts at offset 64) ---
    // 0x40: Type (PT_LOAD = 1)
    elf.extend_from_slice(&1u32.to_le_bytes());

    // 0x44: Flags (PF_R | PF_X = 5)
    elf.extend_from_slice(&5u32.to_le_bytes());

    // 0x48: Offset (0)
    elf.extend_from_slice(&0u64.to_le_bytes());

    // 0x50: Virtual Address (0x400000)
    elf.extend_from_slice(&0x400000u64.to_le_bytes());

    // 0x58: Physical Address (0x400000)
    elf.extend_from_slice(&0x400000u64.to_le_bytes());

    // 0x60: File Size
    elf.extend_from_slice(&total_size.to_le_bytes());

    // 0x68: Memory Size
    elf.extend_from_slice(&total_size.to_le_bytes());

    // 0x70: Align (0x1000)
    elf.extend_from_slice(&0x1000u64.to_le_bytes());

    // --- Code section (starts at offset 120 = 0x78) ---
    elf.extend_from_slice(code);

    Ok(elf)
}

/// Launches the local API server and starts Chromium in app mode pointing to it.
fn run_gui_mode() {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            eprintln!("[Genri] ❌ Failed to bind to local port: {}", e);
            process::exit(1);
        }
    };
    let port = listener.local_addr().unwrap().port();
    let url = format!("http://127.0.0.1:{}", port);
    
    println!("[Genri] 🌐 GUI API Server started at {}", url);
    println!("[Genri] 🚀 Launching Chromium in app mode...");

    // Spawn Chromium in app mode (non-blocking)
    let chromium_spawn = Command::new("chromium")
        .arg(format!("--app={}", url))
        .spawn();

    match chromium_spawn {
        Ok(_) => println!("[Genri] Chromium launched successfully."),
        Err(e) => {
            eprintln!("[Genri] ⚠️  Could not launch chromium directly ({}).", e);
            println!("[Genri] Please open this link in your browser: {}", url);
        }
    }

    // Serve requests
    for stream in listener.incoming() {
        if let Ok(mut stream) = stream {
            handle_connection(&mut stream);
        }
    }
}

/// Handles incoming HTTP connections to our GUI server.
fn handle_connection(stream: &mut TcpStream) {
    let mut buffer = [0; 16384];
    let bytes_read = match stream.read(&mut buffer) {
        Ok(n) => n,
        Err(_) => return,
    };
    let request_str = String::from_utf8_lossy(&buffer[..bytes_read]);
    
    let first_line = match request_str.lines().next() {
        Some(l) => l,
        None => return,
    };
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 2 {
        return;
    }
    let method = parts[0];
    let path = parts[1];

    if method == "GET" && (path == "/" || path == "/index.html") {
        let html = include_str!("ui.html");
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html.len(),
            html
        );
        let _ = stream.write_all(response.as_bytes());
    } else if method == "GET" && path == "/api/status" {
        let status = get_status_json();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            status.len(),
            status
        );
        let _ = stream.write_all(response.as_bytes());
    } else if method == "POST" && path == "/api/run" {
        // Read raw body (the RISC-V code)
        // Find body (everything after \r\n\r\n)
        let body = if let Some(body_start) = request_str.find("\r\n\r\n") {
            &request_str[body_start + 4..]
        } else {
            ""
        };
        let run_result = handle_api_run(body);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            run_result.len(),
            run_result
        );
        let _ = stream.write_all(response.as_bytes());
    } else if method == "POST" && path == "/api/clean" {
        let clean_result = handle_api_clean();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            clean_result.len(),
            clean_result
        );
        let _ = stream.write_all(response.as_bytes());
    } else {
        let body = "Not Found";
        let response = format!(
            "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes());
    }
}

/// Returns the cache status and embedded code as a JSON response.
fn get_status_json() -> String {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = Path::new(&home).join(".cache").join("genri");
    let cached_bin = cache_dir.join("app.native");
    let is_cached = cached_bin.exists();
    let cache_size = if is_cached {
        fs::metadata(&cached_bin).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let embedded_src = include_str!("../app.riscv");
    let host_arch = env::consts::ARCH;

    let escaped_src = escape_json_string(embedded_src);

    format!(
        "{{\"arch\":\"{}\",\"is_cached\":{},\"cache_size\":{},\"cache_path\":\"{}\",\"embedded_src\":\"{}\"}}",
        host_arch,
        is_cached,
        cache_size,
        cached_bin.to_string_lossy().replace('\\', "\\\\"),
        escaped_src
    )
}

/// Compiles and runs a custom RISC-V block, returning compilation logs and exit status in JSON.
fn handle_api_run(body: &str) -> String {
    let temp_output = Path::new(&env::temp_dir()).join("genri_gui_bin");
    
    let mut compilation_log = String::new();
    let target = env::consts::ARCH;
    compilation_log.push_str(&format!("[Genri API] Target detected: {}\\n", target));
    compilation_log.push_str("[Genri API] Parsing RISC-V source...\\n");
    
    let instructions = match parse_riscv_source(body) {
        Ok(insts) => {
            compilation_log.push_str(&format!("[Genri API] Parsed {} instructions successfully.\\n", insts.len()));
            insts
        }
        Err(e) => {
            return format!(
                "{{\"success\":false,\"error\":\"{}\"}}",
                escape_json_string(&e)
            );
        }
    };

    compilation_log.push_str("[Genri API] Translating to native machine code...\\n");
    let native_code = match target {
        "x86_64" => translate_to_x86(&instructions),
        "aarch64" => translate_to_arm64(&instructions),
        other => {
            return format!(
                "{{\"success\":false,\"error\":\"Unsupported host architecture: {}\"}}",
                other
            );
        }
    };
    compilation_log.push_str(&format!("[Genri API] Generated {} bytes of native machine code.\\n", native_code.len()));

    compilation_log.push_str("[Genri API] Generating ELF64 binary wrapper...\\n");
    let elf_bytes = match generate_elf(target, &native_code) {
        Ok(bytes) => bytes,
        Err(e) => {
            return format!(
                "{{\"success\":false,\"error\":\"ELF generation failed: {}\"}}",
                escape_json_string(&e)
            );
        }
    };

    if let Err(e) = fs::write(&temp_output, elf_bytes) {
        return format!(
            "{{\"success\":false,\"error\":\"Failed to write executable: {}\"}}",
            escape_json_string(&e.to_string())
        );
    }

    if let Err(e) = fs::set_permissions(&temp_output, fs::Permissions::from_mode(0o755)) {
        return format!(
            "{{\"success\":false,\"error\":\"Failed to set permissions: {}\"}}",
            escape_json_string(&e.to_string())
        );
    }

    compilation_log.push_str("[Genri API] Executable saved and marked executable.\\n");
    compilation_log.push_str("[Genri API] Running native binary...\\n");

    let start_time = std::time::Instant::now();
    let child_res = Command::new(&temp_output).spawn();
    
    let mut child = match child_res {
        Ok(c) => c,
        Err(e) => {
            return format!(
                "{{\"success\":false,\"error\":\"Failed to spawn binary: {}\"}}",
                escape_json_string(&e.to_string())
            );
        }
    };

    let status = match child.wait() {
        Ok(s) => s,
        Err(e) => {
            return format!(
                "{{\"success\":false,\"error\":\"Error waiting for binary: {}\"}}",
                escape_json_string(&e.to_string())
            );
        }
    };

    let duration = start_time.elapsed().as_micros();
    let exit_code = status.code().unwrap_or(-1);
    
    compilation_log.push_str(&format!("[Genri API] Native binary terminated. Exit Code: {}\\n", exit_code));
    compilation_log.push_str(&format!("[Genri API] Execution time: {} microseconds\\n", duration));

    format!(
        "{{\"success\":true,\"compilation_log\":\"{}\",\"exit_code\":{},\"duration_us\":{}}}",
        escape_json_string(&compilation_log),
        exit_code,
        duration
    )
}

/// Clears cache directory.
fn handle_api_clean() -> String {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    let cache_dir = Path::new(&home).join(".cache").join("genri");
    if cache_dir.exists() {
        if let Err(e) = fs::remove_dir_all(&cache_dir) {
            return format!(
                "{{\"success\":false,\"error\":\"{}\"}}",
                escape_json_string(&e.to_string())
            );
        }
    }
    "{\"success\":true}".to_string()
}

/// Escapes a string to make it safe for json formatting.
fn escape_json_string(s: &str) -> String {
    let mut escaped = String::new();
    for c in s.chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            _ => escaped.push(c),
        }
    }
    escaped
}

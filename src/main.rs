use std::env;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{self, Command};

/// Representation of the supported RV32I instructions in our Core translator.
#[derive(Debug, Clone)]
enum Instruction {
    // Register-Register
    Add { rd: u8, rs1: u8, rs2: u8 },
    Sub { rd: u8, rs1: u8, rs2: u8 },
    And { rd: u8, rs1: u8, rs2: u8 },
    Or  { rd: u8, rs1: u8, rs2: u8 },
    Xor { rd: u8, rs1: u8, rs2: u8 },
    Sll { rd: u8, rs1: u8, rs2: u8 },
    Srl { rd: u8, rs1: u8, rs2: u8 },
    Sra { rd: u8, rs1: u8, rs2: u8 },
    Slt { rd: u8, rs1: u8, rs2: u8 },
    Sltu{ rd: u8, rs1: u8, rs2: u8 },

    // Register-Immediate
    Addi{ rd: u8, rs1: u8, imm: i32 },
    Andi{ rd: u8, rs1: u8, imm: i32 },
    Ori { rd: u8, rs1: u8, imm: i32 },
    Xori{ rd: u8, rs1: u8, imm: i32 },
    Slli{ rd: u8, rs1: u8, shamt: u8 },
    Srli{ rd: u8, rs1: u8, shamt: u8 },
    Srai{ rd: u8, rs1: u8, shamt: u8 },
    Slti{ rd: u8, rs1: u8, imm: i32 },
    Sltiu{ rd: u8, rs1: u8, imm: i32 },

    // Upper Immediates
    Lui { rd: u8, imm: i32 },
    Auipc{ rd: u8, imm: i32 },

    // Jumps & Branches
    Jal { rd: u8, label: String },
    Jalr{ rd: u8, rs1: u8, offset: i32 },
    Beq { rs1: u8, rs2: u8, label: String },
    Bne { rs1: u8, rs2: u8, label: String },
    Blt { rs1: u8, rs2: u8, label: String },
    Bge { rs1: u8, rs2: u8, label: String },
    Bltu{ rs1: u8, rs2: u8, label: String },
    Bgeu{ rs1: u8, rs2: u8, label: String },

    // Memory
    Lw  { rd: u8, rs1: u8, offset: i32 },
    Sw  { rs2: u8, rs1: u8, offset: i32 },

    // Pseudo-instructions / Helpers
    Li  { rd: u8, imm: i32 },
    Ret,
}

#[derive(Debug, Clone)]
enum PatchType {
    X86Jmp32,
    X86Jcc32,
    X86MovVal,
    Arm64Branch26,
    Arm64Branch19 { cond: u32 },
}

#[derive(Debug, Clone)]
struct Patch {
    patch_offset: usize,
    target_label: String,
    patch_type: PatchType,
    instr_offset: usize,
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
    println!("Supported instruction set: RV32I Core (Aritméticas, Lógicas, Saltos, Memoria)");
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

        let (instructions, labels) = match parse_riscv_source(embedded_src) {
            Ok(res) => res,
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
            "x86_64" => translate_to_x86(&instructions, &labels),
            "aarch64" => translate_to_arm64(&instructions, &labels),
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

    let (instructions, labels) = parse_riscv_source(&src)?;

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
        "x86_64" => translate_to_x86(&instructions, &labels),
        "aarch64" => translate_to_arm64(&instructions, &labels),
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
fn parse_riscv_source(src: &str) -> Result<(Vec<Instruction>, std::collections::HashMap<String, usize>), String> {
    let mut instructions = Vec::new();
    let mut labels = std::collections::HashMap::new();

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

        let mut line = line.trim();
        if line.is_empty() {
            continue;
        }

        // Check for label definition
        if let Some(colon_idx) = line.find(':') {
            let label_name = line[..colon_idx].trim().to_string();
            if label_name.is_empty() {
                return Err(format!("Line {}: Empty label name", line_num));
            }
            labels.insert(label_name, instructions.len());
            line = line[colon_idx + 1..].trim();
            if line.is_empty() {
                continue; // Line only contained a label
            }
        }

        // Clean instruction line (replace commas with spaces for parsing)
        let clean_line = line.replace(",", " ");
        let tokens: Vec<&str> = clean_line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let op = tokens[0].to_lowercase();
        let inst = match op.as_str() {
            // Register-Register
            "add" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'add rd, rs1, rs2'", line_num)); }
                Instruction::Add {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "sub" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'sub rd, rs1, rs2'", line_num)); }
                Instruction::Sub {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "and" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'and rd, rs1, rs2'", line_num)); }
                Instruction::And {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "or" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'or rd, rs1, rs2'", line_num)); }
                Instruction::Or {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "xor" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'xor rd, rs1, rs2'", line_num)); }
                Instruction::Xor {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "sll" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'sll rd, rs1, rs2'", line_num)); }
                Instruction::Sll {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "srl" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'srl rd, rs1, rs2'", line_num)); }
                Instruction::Srl {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "sra" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'sra rd, rs1, rs2'", line_num)); }
                Instruction::Sra {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "slt" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'slt rd, rs1, rs2'", line_num)); }
                Instruction::Slt {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }
            "sltu" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'sltu rd, rs1, rs2'", line_num)); }
                Instruction::Sltu {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    rs2: parse_reg(tokens[3])?,
                }
            }

            // Register-Immediate
            "addi" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'addi rd, rs1, imm'", line_num)); }
                Instruction::Addi {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }
            "andi" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'andi rd, rs1, imm'", line_num)); }
                Instruction::Andi {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }
            "ori" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'ori rd, rs1, imm'", line_num)); }
                Instruction::Ori {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }
            "xori" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'xori rd, rs1, imm'", line_num)); }
                Instruction::Xori {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }
            "slli" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'slli rd, rs1, shamt'", line_num)); }
                Instruction::Slli {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    shamt: parse_imm(tokens[3])? as u8,
                }
            }
            "srli" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'srli rd, rs1, shamt'", line_num)); }
                Instruction::Srli {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    shamt: parse_imm(tokens[3])? as u8,
                }
            }
            "srai" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'srai rd, rs1, shamt'", line_num)); }
                Instruction::Srai {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    shamt: parse_imm(tokens[3])? as u8,
                }
            }
            "slti" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'slti rd, rs1, imm'", line_num)); }
                Instruction::Slti {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }
            "sltiu" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'sltiu rd, rs1, imm'", line_num)); }
                Instruction::Sltiu {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: parse_imm(tokens[3])?,
                }
            }

            // Upper Immediates
            "lui" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'lui rd, imm'", line_num)); }
                Instruction::Lui {
                    rd: parse_reg(tokens[1])?,
                    imm: parse_imm(tokens[2])?,
                }
            }
            "auipc" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'auipc rd, imm'", line_num)); }
                Instruction::Auipc {
                    rd: parse_reg(tokens[1])?,
                    imm: parse_imm(tokens[2])?,
                }
            }

            // Jumps & Branches
            "jal" => {
                if tokens.len() < 2 { return Err(format!("Line {}: Expected 'jal [rd], label'", line_num)); }
                if tokens.len() == 3 {
                    Instruction::Jal {
                        rd: parse_reg(tokens[1])?,
                        label: tokens[2].to_string(),
                    }
                } else {
                    Instruction::Jal {
                        rd: 1, // ra
                        label: tokens[1].to_string(),
                    }
                }
            }
            "j" => {
                if tokens.len() < 2 { return Err(format!("Line {}: Expected 'j label'", line_num)); }
                Instruction::Jal {
                    rd: 0, // zero
                    label: tokens[1].to_string(),
                }
            }
            "jalr" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'jalr rd, offset(rs1)'", line_num)); }
                let rd = parse_reg(tokens[1])?;
                let (rs1, offset) = parse_offset_reg(tokens[2])?;
                Instruction::Jalr { rd, rs1, offset }
            }
            "beq" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'beq rs1, rs2, label'", line_num)); }
                Instruction::Beq {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }
            "bne" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'bne rs1, rs2, label'", line_num)); }
                Instruction::Bne {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }
            "blt" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'blt rs1, rs2, label'", line_num)); }
                Instruction::Blt {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }
            "bge" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'bge rs1, rs2, label'", line_num)); }
                Instruction::Bge {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }
            "bltu" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'bltu rs1, rs2, label'", line_num)); }
                Instruction::Bltu {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }
            "bgeu" => {
                if tokens.len() < 4 { return Err(format!("Line {}: Expected 'bgeu rs1, rs2, label'", line_num)); }
                Instruction::Bgeu {
                    rs1: parse_reg(tokens[1])?,
                    rs2: parse_reg(tokens[2])?,
                    label: tokens[3].to_string(),
                }
            }

            // Memory
            "lw" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'lw rd, offset(rs1)'", line_num)); }
                let rd = parse_reg(tokens[1])?;
                let (rs1, offset) = parse_offset_reg(tokens[2])?;
                Instruction::Lw { rd, rs1, offset }
            }
            "sw" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'sw rs2, offset(rs1)'", line_num)); }
                let rs2 = parse_reg(tokens[1])?;
                let (rs1, offset) = parse_offset_reg(tokens[2])?;
                Instruction::Sw { rs2, rs1, offset }
            }

            // Helpers / Pseudos
            "li" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'li rd, imm'", line_num)); }
                Instruction::Li {
                    rd: parse_reg(tokens[1])?,
                    imm: parse_imm(tokens[2])?,
                }
            }
            "mv" => {
                if tokens.len() < 3 { return Err(format!("Line {}: Expected 'mv rd, rs'", line_num)); }
                Instruction::Addi {
                    rd: parse_reg(tokens[1])?,
                    rs1: parse_reg(tokens[2])?,
                    imm: 0,
                }
            }
            "ret" => {
                Instruction::Ret
            }
            _ => {
                return Err(format!("Line {}: Unsupported instruction '{}'", line_num, op));
            }
        };

        instructions.push(inst);
    }

    Ok((instructions, labels))
}

/// Parses offset(reg) syntax like '8(sp)' or '-4(a0)' or raw registers.
fn parse_offset_reg(s: &str) -> Result<(u8, i32), String> {
    let s = s.trim();
    if let Some(open_paren) = s.find('(') {
        if let Some(close_paren) = s.find(')') {
            let offset_str = s[..open_paren].trim();
            let reg_str = s[open_paren + 1..close_paren].trim();
            let offset = if offset_str.is_empty() { 0 } else { parse_imm(offset_str)? };
            let reg = parse_reg(reg_str)?;
            return Ok((reg, offset));
        }
    }
    // Fallback: if no parenthesis, try to parse it as just a register with 0 offset
    if let Ok(reg) = parse_reg(s) {
        return Ok((reg, 0));
    }
    Err(format!("Invalid offset/register format: '{}'", s))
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
        1 => 11,  // ra -> r11
        2 => 15,  // sp -> r15 (virtual stack pointer)
        10 => 0,  // a0 -> rax
        11 => 1,  // a1 -> rcx
        12 => 2,  // a2 -> rdx
        13 => 6,  // a3 -> rsi
        14 => 7,  // a4 -> rdi
        15 => 8,  // a5 -> r8
        16 => 9,  // a6 -> r9
        17 => 10, // a7 -> r10
        5 => 3,   // t0 -> rbx
        6 => 13,  // t1 -> r13
        7 => 14,  // t2 -> r14
        0 => 5,   // x0 -> rbp (zero register)
        _ => 5,
    }
}

/// Maps a RISC-V register (0..31) to an ARM64 register code (0..31).
fn map_reg_to_arm64(r: u8) -> u8 {
    match r {
        1 => 30,  // ra -> x30 (LR)
        2 => 15,  // sp -> x15 (virtual stack pointer)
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
        5 => 16,  // t0 -> x16
        6 => 17,  // t1 -> x17
        7 => 18,  // t2 -> x18
        0 => 31,  // x0 -> xzr
        _ => 31,
    }
}

/// Translates a vector of parsed RISC-V instructions into x86_64 machine code bytes.
fn translate_to_x86(
    instructions: &[Instruction],
    labels: &std::collections::HashMap<String, usize>,
) -> Vec<u8> {
    let mut code = Vec::new();
    let mut instr_offsets = Vec::new();
    let mut patches = Vec::new();

    // 1. Initialize our designated zero register (rbp, index 5) to 0:
    // xor rbp, rbp -> 48 31 ed
    instr_offsets.push(code.len());
    code.extend_from_slice(&[0x48, 0x31, 0xed]);

    // 2. Initialize our designated stack pointer virtual register (r15, index 15) to rsp:
    // mov r15, rsp -> 49 89 e7
    instr_offsets.push(code.len());
    code.extend_from_slice(&[0x49, 0x89, 0xe7]);

    for inst in instructions {
        instr_offsets.push(code.len());
        
        match inst {
            Instruction::Add { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // add r_rd, r_rs2
                let rex_a = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_a = 0xc0 + (r_rs2 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_a, 0x01, modrm_a]);
            }
            Instruction::Sub { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // sub r_rd, r_rs2
                let rex_s = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xc0 + (r_rs2 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0x29, modrm_s]);
            }
            Instruction::And { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // and r_rd, r_rs2
                let rex_a = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_a = 0xc0 + (r_rs2 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_a, 0x21, modrm_a]);
            }
            Instruction::Or { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // or r_rd, r_rs2
                let rex_o = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_o = 0xc0 + (r_rs2 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_o, 0x09, modrm_o]);
            }
            Instruction::Xor { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // xor r_rd, r_rs2
                let rex_x = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_x = 0xc0 + (r_rs2 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x31, modrm_x]);
            }
            Instruction::Sll { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov rcx, r_rs2
                let rex_c = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | 0;
                let modrm_c = 0xc0 + (r_rs2 % 8) * 8 + 1;
                code.extend_from_slice(&[rex_c, 0x89, modrm_c]);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // shl r_rd, cl
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xe0 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xd3, modrm_s]);
            }
            Instruction::Srl { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov rcx, r_rs2
                let rex_c = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | 0;
                let modrm_c = 0xc0 + (r_rs2 % 8) * 8 + 1;
                code.extend_from_slice(&[rex_c, 0x89, modrm_c]);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // shr r_rd, cl
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xe8 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xd3, modrm_s]);
            }
            Instruction::Sra { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // mov rcx, r_rs2
                let rex_c = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | 0;
                let modrm_c = 0xc0 + (r_rs2 % 8) * 8 + 1;
                code.extend_from_slice(&[rex_c, 0x89, modrm_c]);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // sar r_rd, cl
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xf8 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xd3, modrm_s]);
            }
            Instruction::Slt { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // xor r_rd, r_rd
                let rex_x = 0x48 | (if r_rd >= 8 { 5 } else { 0 });
                let modrm_x = 0xc0 + (r_rd % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x31, modrm_x]);

                // cmp r_rs1, r_rs2
                let rex_c = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm_c = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex_c, 0x39, modrm_c]);

                // setl low_rd
                let rex_se = if r_rd >= 8 { 0x41 } else { 0x40 };
                let modrm_se = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex_se, 0x0f, 0x9c, modrm_se]);
            }
            Instruction::Sltu { rd, rs1, rs2 } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);

                // xor r_rd, r_rd
                let rex_x = 0x48 | (if r_rd >= 8 { 5 } else { 0 });
                let modrm_x = 0xc0 + (r_rd % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x31, modrm_x]);

                // cmp r_rs1, r_rs2
                let rex_c = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm_c = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex_c, 0x39, modrm_c]);

                // setb low_rd
                let rex_se = if r_rd >= 8 { 0x41 } else { 0x40 };
                let modrm_se = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex_se, 0x0f, 0x92, modrm_se]);
            }

            Instruction::Addi { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // add r_rd, imm32
                let rex_a = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_a = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex_a, 0x81, modrm_a]);
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Andi { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // and r_rd, imm32
                let rex_a = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_a = 0xe0 + (r_rd % 8);
                code.extend_from_slice(&[rex_a, 0x81, modrm_a]);
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Ori { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // or r_rd, imm32
                let rex_o = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_o = 0xc8 + (r_rd % 8);
                code.extend_from_slice(&[rex_o, 0x81, modrm_o]);
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Xori { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // xor r_rd, imm32
                let rex_x = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_x = 0xf0 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x81, modrm_x]);
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Slli { rd, rs1, shamt } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // shl r_rd, shamt
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xe0 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xc1, modrm_s, *shamt]);
            }
            Instruction::Srli { rd, rs1, shamt } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // shr r_rd, shamt
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xe8 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xc1, modrm_s, *shamt]);
            }
            Instruction::Srai { rd, rs1, shamt } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                // sar r_rd, shamt
                let rex_s = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm_s = 0xf8 + (r_rd % 8);
                code.extend_from_slice(&[rex_s, 0xc1, modrm_s, *shamt]);
            }
            Instruction::Slti { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // xor r_rd, r_rd
                let rex_x = 0x48 | (if r_rd >= 8 { 5 } else { 0 });
                let modrm_x = 0xc0 + (r_rd % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x31, modrm_x]);

                // cmp r_rs1, imm32
                let rex_c = 0x48 | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm_c = 0xf8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex_c, 0x81, modrm_c]);
                code.extend_from_slice(&(*imm).to_le_bytes());

                // setl low_rd
                let rex_se = if r_rd >= 8 { 0x41 } else { 0x40 };
                let modrm_se = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex_se, 0x0f, 0x9c, modrm_se]);
            }
            Instruction::Sltiu { rd, rs1, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // xor r_rd, r_rd
                let rex_x = 0x48 | (if r_rd >= 8 { 5 } else { 0 });
                let modrm_x = 0xc0 + (r_rd % 8) * 8 + (r_rd % 8);
                code.extend_from_slice(&[rex_x, 0x31, modrm_x]);

                // cmp r_rs1, imm32
                let rex_c = 0x48 | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm_c = 0xf8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex_c, 0x81, modrm_c]);
                code.extend_from_slice(&(*imm).to_le_bytes());

                // setb low_rd
                let rex_se = if r_rd >= 8 { 0x41 } else { 0x40 };
                let modrm_se = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex_se, 0x0f, 0x92, modrm_se]);
            }

            Instruction::Lui { rd, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let shifted_imm = *imm << 12;

                // mov r_rd, shifted_imm
                let rex = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex, 0xc7, modrm]);
                code.extend_from_slice(&shifted_imm.to_le_bytes());
            }
            Instruction::Auipc { rd, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let pc = 0x400078 + code.len() as i32;
                let val = pc + (*imm << 12);

                // mov r_rd, val
                let rex = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rd % 8);
                code.extend_from_slice(&[rex, 0xc7, modrm]);
                code.extend_from_slice(&val.to_le_bytes());
            }

            Instruction::Jal { rd, label } => {
                let r_rd = map_reg_to_x86(*rd);
                let instr_start = code.len();

                if *rd != 0 {
                    // mov r_rd, next_ip
                    let rex = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                    let modrm = 0xc0 + (r_rd % 8);
                    code.extend_from_slice(&[rex, 0xc7, modrm]);
                    let val_offset = code.len();
                    code.extend_from_slice(&[0; 4]); // placeholder

                    // jmp rel32
                    code.push(0xe9);
                    let jmp_offset = code.len();
                    code.extend_from_slice(&[0; 4]); // placeholder

                    patches.push(Patch {
                        patch_offset: val_offset,
                        target_label: label.clone(),
                        patch_type: PatchType::X86MovVal,
                        instr_offset: instr_start,
                    });
                    patches.push(Patch {
                        patch_offset: jmp_offset,
                        target_label: label.clone(),
                        patch_type: PatchType::X86Jmp32,
                        instr_offset: instr_start,
                    });
                } else {
                    // jmp rel32
                    code.push(0xe9);
                    let jmp_offset = code.len();
                    code.extend_from_slice(&[0; 4]); // placeholder

                    patches.push(Patch {
                        patch_offset: jmp_offset,
                        target_label: label.clone(),
                        patch_type: PatchType::X86Jmp32,
                        instr_offset: instr_start,
                    });
                }
            }
            Instruction::Jalr { rd, rs1, offset } => {
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r11, r_rs1
                let rex_m = 0x48 | (if r_rs1 >= 8 { 4 } else { 0 }) | 1;
                let modrm_m = 0xc0 + (r_rs1 % 8) * 8 + 3;
                code.extend_from_slice(&[rex_m, 0x89, modrm_m]);

                if *offset != 0 {
                    // add r11, offset
                    code.extend_from_slice(&[0x49, 0x81, 0xc3]);
                    code.extend_from_slice(&(*offset).to_le_bytes());
                }

                if *rd != 0 {
                    // mov r_rd, next_ip
                    let rex = 0x48 | (if r_rd >= 8 { 1 } else { 0 });
                    let modrm = 0xc0 + (r_rd % 8);
                    code.extend_from_slice(&[rex, 0xc7, modrm]);
                    let next_ip = 0x400078 + (code.len() + 4 + 3) as i32;
                    code.extend_from_slice(&next_ip.to_le_bytes());
                }

                // jmp *r11
                code.extend_from_slice(&[0x41, 0xff, 0xe3]);
            }

            Instruction::Beq { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // je rel32
                code.extend_from_slice(&[0x0f, 0x84]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }
            Instruction::Bne { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // jne rel32
                code.extend_from_slice(&[0x0f, 0x85]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }
            Instruction::Blt { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // jl rel32
                code.extend_from_slice(&[0x0f, 0x8c]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }
            Instruction::Bge { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // jge rel32
                code.extend_from_slice(&[0x0f, 0x8d]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }
            Instruction::Bltu { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // jb rel32
                code.extend_from_slice(&[0x0f, 0x82]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }
            Instruction::Bgeu { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_x86(*rs1);
                let r_rs2 = map_reg_to_x86(*rs2);
                let instr_start = code.len();

                // cmp r_rs1, r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0xc0 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x39, modrm]);

                // jae rel32
                code.extend_from_slice(&[0x0f, 0x83]);
                let jmp_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: jmp_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::X86Jcc32,
                    instr_offset: instr_start,
                });
            }

            Instruction::Lw { rd, rs1, offset } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov r_rd, [r_rs1 + offset32]
                let rex = 0x48 | (if r_rd >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0x80 + (r_rd % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x8b, modrm]);
                code.extend_from_slice(&(*offset).to_le_bytes());
            }
            Instruction::Sw { rs2, rs1, offset } => {
                let r_rs2 = map_reg_to_x86(*rs2);
                let r_rs1 = map_reg_to_x86(*rs1);

                // mov [r_rs1 + offset32], r_rs2
                let rex = 0x48 | (if r_rs2 >= 8 { 4 } else { 0 }) | (if r_rs1 >= 8 { 1 } else { 0 });
                let modrm = 0x80 + (r_rs2 % 8) * 8 + (r_rs1 % 8);
                code.extend_from_slice(&[rex, 0x89, modrm]);
                code.extend_from_slice(&(*offset).to_le_bytes());
            }

            Instruction::Li { rd, imm } => {
                if *rd == 0 { continue; }
                let r_rd = map_reg_to_x86(*rd);
                if r_rd < 8 {
                    code.extend_from_slice(&[0x48, 0xc7, 0xc0 + r_rd]);
                } else {
                    code.extend_from_slice(&[0x49, 0xc7, 0xc0 + (r_rd - 8)]);
                }
                code.extend_from_slice(&(*imm).to_le_bytes());
            }
            Instruction::Ret => {
                // Exit syscall: mov rdi, rax; mov eax, 60; syscall
                code.extend_from_slice(&[0x48, 0x89, 0xc7, 0xb8, 0x3c, 0x00, 0x00, 0x00, 0x0f, 0x05]);
            }
        }
    }

    instr_offsets.push(code.len());

    // Apply patches
    for patch in patches {
        let target_idx = match labels.get(&patch.target_label) {
            Some(idx) => *idx,
            None => 0,
        };
        let target_native_offset = instr_offsets[target_idx + 2];
        
        match patch.patch_type {
            PatchType::X86Jmp32 => {
                let next_instr_offset = patch.patch_offset + 4;
                let rel = (target_native_offset as i32) - (next_instr_offset as i32);
                code[patch.patch_offset..patch.patch_offset + 4].copy_from_slice(&rel.to_le_bytes());
            }
            PatchType::X86Jcc32 => {
                let next_instr_offset = patch.patch_offset + 4;
                let rel = (target_native_offset as i32) - (next_instr_offset as i32);
                code[patch.patch_offset..patch.patch_offset + 4].copy_from_slice(&rel.to_le_bytes());
            }
            PatchType::X86MovVal => {
                let next_instr_offset = patch.instr_offset + 12;
                let next_vaddr = 0x400078 + next_instr_offset as i32;
                code[patch.patch_offset..patch.patch_offset + 4].copy_from_slice(&next_vaddr.to_le_bytes());
            }
            _ => {}
        }
    }

    // Safeguard sys_exit syscall at the end
    code.extend_from_slice(&[0x48, 0x89, 0xc7, 0xb8, 0x3c, 0x00, 0x00, 0x00, 0x0f, 0x05]);

    code
}

/// Translates a vector of parsed RISC-V instructions into ARM64/AArch64 machine code bytes.
fn translate_to_arm64(
    instructions: &[Instruction],
    labels: &std::collections::HashMap<String, usize>,
) -> Vec<u8> {
    let mut code = Vec::new();
    let mut instr_offsets = Vec::new();
    let mut patches = Vec::new();

    // In ARM64, we initialize x15 (mapped to sp/x2) to sp:
    // add x15, sp, #0 -> ef 03 00 91
    instr_offsets.push(code.len());
    code.extend_from_slice(&0x910003efu32.to_le_bytes());

    for inst in instructions {
        instr_offsets.push(code.len());

        match inst {
            Instruction::Add { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0x8b000000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Sub { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0xcb000000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::And { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0x8a000000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Or { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0xaa000000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Xor { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0xca000000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Sll { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0x9ac02000 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Srl { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0x9ac02400 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Sra { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let word = 0x9ac02800 | (r_rs2 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&word.to_le_bytes());
            }
            Instruction::Slt { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp_word = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                let cset_word = 0x9a9f27e0 | r_rd;
                
                code.extend_from_slice(&cmp_word.to_le_bytes());
                code.extend_from_slice(&cset_word.to_le_bytes());
            }
            Instruction::Sltu { rd, rs1, rs2 } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp_word = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                let cset_word = 0x9a9f37e0 | r_rd;
                
                code.extend_from_slice(&cmp_word.to_le_bytes());
                code.extend_from_slice(&cset_word.to_le_bytes());
            }

            Instruction::Addi { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                
                if *imm >= 0 {
                    let imm12 = (*imm & 0xfff) as u32;
                    let word = 0x91000000 | (imm12 << 10) | (r_rs1 << 5) | r_rd;
                    code.extend_from_slice(&word.to_le_bytes());
                } else {
                    let imm12 = (-(*imm) & 0xfff) as u32;
                    let word = 0xd1000000 | (imm12 << 10) | (r_rs1 << 5) | r_rd;
                    code.extend_from_slice(&word.to_le_bytes());
                }
            }
            Instruction::Andi { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*imm & 0xffff) as u32) << 5) | 9;
                let and_w = 0x8a000000 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&and_w.to_le_bytes());
            }
            Instruction::Ori { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*imm & 0xffff) as u32) << 5) | 9;
                let orr_w = 0xaa000000 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&orr_w.to_le_bytes());
            }
            Instruction::Xori { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*imm & 0xffff) as u32) << 5) | 9;
                let eor_w = 0xca000000 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&eor_w.to_le_bytes());
            }
            Instruction::Slli { rd, rs1, shamt } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | ((*shamt as u32) << 5) | 9;
                let lsl_w = 0x9ac02000 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&lsl_w.to_le_bytes());
            }
            Instruction::Srli { rd, rs1, shamt } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | ((*shamt as u32) << 5) | 9;
                let lsr_w = 0x9ac02400 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&lsr_w.to_le_bytes());
            }
            Instruction::Srai { rd, rs1, shamt } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | ((*shamt as u32) << 5) | 9;
                let asr_w = 0x9ac02800 | (9 << 16) | (r_rs1 << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&asr_w.to_le_bytes());
            }
            Instruction::Slti { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*imm & 0xffff) as u32) << 5) | 9;
                code.extend_from_slice(&movz.to_le_bytes());
                if *imm > 0xffff || *imm < 0 {
                    let movk = 0xf2a00000 | ((((*imm >> 16) & 0xffff) as u32) << 5) | 9;
                    code.extend_from_slice(&movk.to_le_bytes());
                }

                let cmp_w = 0xeb00001f | (9 << 16) | (r_rs1 << 5);
                let cset_w = 0x9a9f27e0 | r_rd;

                code.extend_from_slice(&cmp_w.to_le_bytes());
                code.extend_from_slice(&cset_w.to_le_bytes());
            }
            Instruction::Sltiu { rd, rs1, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*imm & 0xffff) as u32) << 5) | 9;
                code.extend_from_slice(&movz.to_le_bytes());
                if *imm > 0xffff || *imm < 0 {
                    let movk = 0xf2a00000 | ((((*imm >> 16) & 0xffff) as u32) << 5) | 9;
                    code.extend_from_slice(&movk.to_le_bytes());
                }

                let cmp_w = 0xeb00001f | (9 << 16) | (r_rs1 << 5);
                let cset_w = 0x9a9f37e0 | r_rd;

                code.extend_from_slice(&cmp_w.to_le_bytes());
                code.extend_from_slice(&cset_w.to_le_bytes());
            }

            Instruction::Lui { rd, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let shifted_imm = (*imm << 12) as u32;

                let movz = 0xd2800000 | ((shifted_imm & 0xffff) << 5) | r_rd;
                let movk = 0xf2a00000 | (((shifted_imm >> 16) & 0xffff) << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&movk.to_le_bytes());
            }
            Instruction::Auipc { rd, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let pc = 0x400078 + code.len() as i32;
                let val = (pc + (*imm << 12)) as u32;

                let movz = 0xd2800000 | ((val & 0xffff) << 5) | r_rd;
                let movk = 0xf2a00000 | (((val >> 16) & 0xffff) << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                code.extend_from_slice(&movk.to_le_bytes());
            }

            Instruction::Jal { rd, label } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;

                if *rd != 0 {
                    let adr = 0x30000040 | r_rd;
                    code.extend_from_slice(&adr.to_le_bytes());

                    let b_offset = code.len();
                    code.extend_from_slice(&[0; 4]);

                    patches.push(Patch {
                        patch_offset: b_offset,
                        target_label: label.clone(),
                        patch_type: PatchType::Arm64Branch26,
                        instr_offset: b_offset,
                    });
                } else {
                    let b_offset = code.len();
                    code.extend_from_slice(&[0; 4]);

                    patches.push(Patch {
                        patch_offset: b_offset,
                        target_label: label.clone(),
                        patch_type: PatchType::Arm64Branch26,
                        instr_offset: b_offset,
                    });
                }
            }
            Instruction::Jalr { rd, rs1, offset } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let mov_x9 = 0xaa0003e9 | (r_rs1 << 16);
                code.extend_from_slice(&mov_x9.to_le_bytes());

                if *offset != 0 {
                    if *offset >= 0 {
                        let add_offset = 0x91000129 | (((*offset & 0xfff) as u32) << 10);
                        code.extend_from_slice(&add_offset.to_le_bytes());
                    } else {
                        let sub_offset = 0xd1000129 | (((-(*offset) & 0xfff) as u32) << 10);
                        code.extend_from_slice(&sub_offset.to_le_bytes());
                    }
                }

                if *rd != 0 {
                    let adr = 0x30000040 | r_rd;
                    code.extend_from_slice(&adr.to_le_bytes());
                }

                code.extend_from_slice(&0xd61f0120u32.to_le_bytes());
            }

            Instruction::Beq { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 0 },
                    instr_offset: b_offset,
                });
            }
            Instruction::Bne { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 1 },
                    instr_offset: b_offset,
                });
            }
            Instruction::Blt { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 11 },
                    instr_offset: b_offset,
                });
            }
            Instruction::Bge { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 10 },
                    instr_offset: b_offset,
                });
            }
            Instruction::Bltu { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 3 },
                    instr_offset: b_offset,
                });
            }
            Instruction::Bgeu { rs1, rs2, label } => {
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;

                let cmp = 0xeb00001f | (r_rs2 << 16) | (r_rs1 << 5);
                code.extend_from_slice(&cmp.to_le_bytes());

                let b_offset = code.len();
                code.extend_from_slice(&[0; 4]);

                patches.push(Patch {
                    patch_offset: b_offset,
                    target_label: label.clone(),
                    patch_type: PatchType::Arm64Branch19 { cond: 2 },
                    instr_offset: b_offset,
                });
            }

            Instruction::Lw { rd, rs1, offset } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*offset & 0xffff) as u32) << 5) | 9;
                code.extend_from_slice(&movz.to_le_bytes());
                if *offset > 0xffff || *offset < 0 {
                    let movk = 0xf2a00000 | ((((*offset >> 16) & 0xffff) as u32) << 5) | 9;
                    code.extend_from_slice(&movk.to_le_bytes());
                }

                let add_w = 0x8b090000 | (r_rs1 << 5) | 9;
                code.extend_from_slice(&add_w.to_le_bytes());

                let ldr = 0xb9400120 | r_rd;
                code.extend_from_slice(&ldr.to_le_bytes());
            }
            Instruction::Sw { rs2, rs1, offset } => {
                let r_rs2 = map_reg_to_arm64(*rs2) as u32;
                let r_rs1 = map_reg_to_arm64(*rs1) as u32;

                let movz = 0xd2800000 | (((*offset & 0xffff) as u32) << 5) | 9;
                code.extend_from_slice(&movz.to_le_bytes());
                if *offset > 0xffff || *offset < 0 {
                    let movk = 0xf2a00000 | ((((*offset >> 16) & 0xffff) as u32) << 5) | 9;
                    code.extend_from_slice(&movk.to_le_bytes());
                }

                let add_w = 0x8b090000 | (r_rs1 << 5) | 9;
                code.extend_from_slice(&add_w.to_le_bytes());

                let str_w = 0xb9000120 | r_rs2;
                code.extend_from_slice(&str_w.to_le_bytes());
            }

            Instruction::Li { rd, imm } => {
                let r_rd = map_reg_to_arm64(*rd) as u32;
                let imm16_low = (*imm & 0xffff) as u32;
                let movz = 0xd2800000 | (imm16_low << 5) | r_rd;
                code.extend_from_slice(&movz.to_le_bytes());
                if *imm > 0xffff || *imm < 0 {
                    let imm16_high = ((*imm >> 16) & 0xffff) as u32;
                    let movk = 0xf2a00000 | (imm16_high << 5) | r_rd;
                    code.extend_from_slice(&movk.to_le_bytes());
                }
            }
            Instruction::Ret => {
                code.extend_from_slice(&0xd2800b98u32.to_le_bytes());
                code.extend_from_slice(&0xd4000001u32.to_le_bytes());
            }
        }
    }

    instr_offsets.push(code.len());

    // Apply patches
    for patch in patches {
        let target_idx = match labels.get(&patch.target_label) {
            Some(idx) => *idx,
            None => 0,
        };
        let target_native_offset = instr_offsets[target_idx + 1];
        
        match patch.patch_type {
            PatchType::Arm64Branch26 => {
                let rel_bytes = (target_native_offset as i32) - (patch.instr_offset as i32);
                let rel_words = rel_bytes / 4;
                let inst = 0x14000000 | ((rel_words as u32) & 0x03ffffff);
                code[patch.patch_offset..patch.patch_offset + 4].copy_from_slice(&inst.to_le_bytes());
            }
            PatchType::Arm64Branch19 { cond } => {
                let rel_bytes = (target_native_offset as i32) - (patch.instr_offset as i32);
                let rel_words = rel_bytes / 4;
                let inst = 0x54000000 | (((rel_words as u32) & 0x7ffff) << 5) | cond;
                code[patch.patch_offset..patch.patch_offset + 4].copy_from_slice(&inst.to_le_bytes());
            }
            _ => {}
        }
    }

    // Safeguard exit syscall
    code.extend_from_slice(&0xd2800b98u32.to_le_bytes());
    code.extend_from_slice(&0xd4000001u32.to_le_bytes());

    code
}

/// Generates a valid ELF executable format wrapping the native instruction code.
fn generate_elf(arch: &str, code: &[u8]) -> Result<Vec<u8>, String> {
    let mut elf = Vec::new();
    let code_len = code.len() as u64;
    let total_size = 120 + code_len; // 64 (ELF Header) + 56 (Program Header) = 120

    // --- ELF Header (64 bytes) ---
    elf.extend_from_slice(&[0x7f, 0x45, 0x4c, 0x46]); // \x7fELF
    elf.push(0x02); // Class: 64-bit
    elf.push(0x01); // Data: little-endian
    elf.push(0x01); // Version: 1
    elf.push(0x00); // OS/ABI: System V
    elf.extend_from_slice(&[0x00; 8]); // ABI Version & Padding

    elf.extend_from_slice(&[0x02, 0x00]); // Type: ET_EXEC (Executable)
    match arch {
        "x86_64" => {
            elf.extend_from_slice(&[0x3e, 0x00]); // Machine: EM_X86_64
        }
        "aarch64" => {
            elf.extend_from_slice(&[0xb7, 0x00]); // Machine: EM_AARCH64
        }
        _ => return Err(format!("Unsupported architecture for ELF generation: {}", arch)),
    }

    elf.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]); // Version: 1
    elf.extend_from_slice(&0x400078u64.to_le_bytes()); // Entry point virtual address (0x400078)
    elf.extend_from_slice(&64u64.to_le_bytes()); // Program header table offset (64)
    elf.extend_from_slice(&0u64.to_le_bytes()); // Section header table offset (0)
    elf.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // Flags
    elf.extend_from_slice(&64u16.to_le_bytes()); // ELF header size (64 bytes)
    elf.extend_from_slice(&56u16.to_le_bytes()); // Program header table entry size (56 bytes)
    elf.extend_from_slice(&1u16.to_le_bytes()); // Program header table entry count (1)
    elf.extend_from_slice(&0u16.to_le_bytes()); // Section header table entry size (0)
    elf.extend_from_slice(&0u16.to_le_bytes()); // Section header table entry count (0)
    elf.extend_from_slice(&0u16.to_le_bytes()); // Section header string table index (0)

    // --- Program Header (56 bytes, starts at offset 64) ---
    elf.extend_from_slice(&1u32.to_le_bytes()); // Type (PT_LOAD = 1)
    elf.extend_from_slice(&5u32.to_le_bytes()); // Flags (PF_R | PF_X = 5)
    elf.extend_from_slice(&0u64.to_le_bytes()); // Offset (0)
    elf.extend_from_slice(&0x400000u64.to_le_bytes()); // Virtual Address (0x400000)
    elf.extend_from_slice(&0x400000u64.to_le_bytes()); // Physical Address (0x400000)
    elf.extend_from_slice(&total_size.to_le_bytes()); // File Size
    elf.extend_from_slice(&total_size.to_le_bytes()); // Memory Size
    elf.extend_from_slice(&0x1000u64.to_le_bytes()); // Align (0x1000)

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
    
    let (instructions, labels) = match parse_riscv_source(body) {
        Ok(res) => {
            compilation_log.push_str(&format!("[Genri API] Parsed {} instructions successfully.\\n", res.0.len()));
            res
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
        "x86_64" => translate_to_x86(&instructions, &labels),
        "aarch64" => translate_to_arm64(&instructions, &labels),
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

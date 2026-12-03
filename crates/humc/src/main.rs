use std::env;
use std::fs;
use std::process;

fn print_usage() {
    eprintln!("HUM Toolchain v0.2");
    eprintln!("Usage:");
    eprintln!("  hum run   <input.hum>                             Execute standalone on host");
    eprintln!("  hum build <input.hum> -o <out.bin> [--base HEX]   Compile M68k SRAM binary");
    eprintln!("  hum rom   <input.hum> -o <out.rom>                Compile 64 KB M68k ROM");
}

fn parse_u32_arg(s: &str) -> Result<u32, String> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).map_err(|_| format!("Invalid hex address '{}'", s))
    } else if let Some(hex) = trimmed.strip_prefix('$') {
        u32::from_str_radix(hex, 16).map_err(|_| format!("Invalid hex address '{}'", s))
    } else {
        trimmed.parse::<u32>().map_err(|_| format!("Invalid integer '{}'", s))
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        print_usage();
        process::exit(1);
    }

    let mode = args[1].as_str();
    let input_path = &args[2];

    let source = match fs::read_to_string(input_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Error reading '{}': {}", input_path, e);
            process::exit(1);
        }
    };

    if mode == "run" {
        match humc::run_standalone(&source) {
            Ok(code) => process::exit(code as i32),
            Err(err) => {
                eprintln!("HUM RUNTIME ERROR [{}]: {}", input_path, err);
                process::exit(1);
            }
        }
    }

    let mut output_path: Option<String> = None;
    let mut base_addr: u32 = 0x012000;

    let mut i = 3;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("Error: missing path after -o");
                    process::exit(1);
                }
                output_path = Some(args[i].clone());
            }
            "--base" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("Error: missing address after --base");
                    process::exit(1);
                }
                base_addr = parse_u32_arg(&args[i]).unwrap_or_else(|e| {
                    eprintln!("Error: {}", e);
                    process::exit(1);
                });
            }
            other => {
                eprintln!("Unknown argument '{}'", other);
                print_usage();
                process::exit(1);
            }
        }
        i += 1;
    }

    let out_file = output_path.unwrap_or_else(|| {
        eprintln!("Error: -o <output> is required");
        process::exit(1);
    });

    let binary = match mode {
        "rom" => humc::compile_to_m68k_rom(&source),
        "build" | "bin" => humc::compile_to_sram_bin(&source, base_addr),
        other => {
            eprintln!("Unknown mode '{}'", other);
            print_usage();
            process::exit(1);
        }
    };

    match binary {
        Ok(bytes) => {
            fs::write(&out_file, &bytes).unwrap_or_else(|e| {
                eprintln!("Error writing '{}': {}", out_file, e);
                process::exit(1);
            });
            println!("OK -> {} ({} bytes)", out_file, bytes.len());
        }
        Err(err) => {
            eprintln!("COMPILE ERROR [{}]: {}", input_path, err);
            process::exit(1);
        }
    }
}
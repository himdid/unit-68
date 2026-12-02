use std::env;
use std::fs;

fn main() {
    let args: Vec<String> = env::args().collect();

    let (source, out_path) = if args.len() >= 2 {
        let in_path = &args[1];
        let out = args.get(2).cloned().unwrap_or_else(|| "boot.rom".to_string());
        let src = fs::read_to_string(in_path)
            .unwrap_or_else(|e| panic!("Failed to read '{}': {}", in_path, e));
        (src, out)
    } else {
        let sample = r#"
            -- boot.hum --

            UART_TX = 0xFF0002
            VRAM    = 0xF00000

            /putc ch.b
                UART_TX.b <- ch
            \

            /puts str.l
                i.l <- 0
                @ (str + i).b != 0
                    putc (str + i).b
                    i <- i + 1
                ;
            \

            /main
                puts "UNIT-68 / SLAG OS ONLINE\r\n"
                x.l <- 0
                @ x < 10
                    (VRAM + x).b <- 0xFF
                    x <- x + 1
                ;
                halt
            \
        "#;
        (sample.to_string(), "boot.rom".to_string())
    };

    match humc::compile_to_m68k_rom(&source) {
        Ok(rom) => {
            fs::write(&out_path, &rom).expect("Failed to write ROM file");
            println!("humc: compiled {} bytes -> {}", rom.len(), out_path);
        }
        Err(err) => {
            eprintln!("humc error: {}", err);
            std::process::exit(1);
        }
    }
}
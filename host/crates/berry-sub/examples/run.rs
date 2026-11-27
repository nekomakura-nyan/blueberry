use std::env;

fn main() {
    let path = match env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: cargo run -p berry-sub --example run -- <script.be>");
            std::process::exit(2);
        }
    };

    let mut vm = berry_sub::Vm::new();
    match vm.eval_file(&path) {
        Ok(value) => {
            for line in vm.take_output() {
                println!("{line}");
            }
            println!("=> {}", value.display_string());
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

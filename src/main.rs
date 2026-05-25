mod commands;
mod utils;
mod repository;

#[cfg(test)]
mod test_support;

use clap::Parser;
use commands::bigbang::bigbang;
use commands::add::add;
use commands::commit::commit;
use commands::diff::diff;

#[derive(Parser)]
struct Cli {
    command: String,
    args: Vec<String>,
}

fn main() {
    let req = Cli::parse();

    match req.command.as_str() {
        "bigbang" => {
            if let Err(e) = bigbang(req.args) {
                eprintln!("Erro ao criar o repositório: {}", e);
            }
        },
         "add" => {
            if let Err(e) = add(req.args) {
                eprintln!("Erro ao adicionar arquivo: {}", e);
            }
        },
         "commit" => {
            if let Err(e) = commit(req.args) {
                eprintln!("Erro ao criar commit: {}", e);
            }
        },
        "diff" => {
            if let Err(e) = diff(req.args) {
                eprintln!("Erro ao executar diff: {}", e);
            }
        },
        _ => println!("Unknown command: {}", req.command),
    }
}
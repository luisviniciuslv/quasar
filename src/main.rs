mod commands;
mod repository;
mod services;
mod repo;
mod domain;

#[cfg(test)]
mod test_support;

use clap::Parser;
use commands::bigbang::bigbang;
use commands::add::add;
use commands::commit::commit;
use commands::diff::diff;
use commands::debug_objects::debug_objects;
use commands::show_tree::show_tree;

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
        "debug-objects" => {
            if let Err(e) = debug_objects(req.args) {
                eprintln!("Erro ao criar o repositorio debug: {}", e);
            }
        },
        "show-tree" => {
            if let Err(e) = show_tree(req.args) {
                eprintln!("Erro ao executar show-tree: {}", e);
            }
        },
        _ => println!("Unknown command: {}", req.command),
    }
}
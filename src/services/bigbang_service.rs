// Como funciona: cria a estrutura base do repositorio .quasar.
// Papel no codigo: centraliza o fluxo do comando `bigbang` fora da CLI.

use std::{fs, io};
use std::path::Path;
use crate::repository::write_index;

// Como funciona: valida estado atual e cria pastas/arquivos essenciais.
// Papel no codigo: inicializa repositorio com layout padrao.
pub(crate) fn run_bigbang(_args: Vec<String>) -> io::Result<()> {
    let repo_dir = Path::new(".quasar");
    let objects_dir = repo_dir.join("objects");
    let blobs_dir = objects_dir.join("blobs");
    let trees_dir = objects_dir.join("trees");
    let commits_dir = objects_dir.join("commits");
    let heads_dir = repo_dir.join("refs/heads");
    let head_file = repo_dir.join("HEAD");
    let index_file = repo_dir.join("index");

    if repo_dir.exists() {
        if !repo_dir.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                ".quasar existe e nao e um diretorio",
            ));
        }

        let all_present = objects_dir.exists()
            && heads_dir.exists()
            && head_file.exists()
            && index_file.exists();

        if all_present {
            println!("Repositorio ja inicializado em {:?}", repo_dir);
            return Ok(());
        }

        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Repositorio parcial detectado: faltam arquivos essenciais",
        ));
    }

    fs::create_dir_all(&objects_dir)?;
    fs::create_dir_all(&blobs_dir)?;
    fs::create_dir_all(&trees_dir)?;
    fs::create_dir_all(&commits_dir)?;

    fs::create_dir_all(&heads_dir)?;

    if !head_file.exists() {
        fs::write(&head_file, "ref: refs/heads/main\n")?;
    }
    write_index(&[])?;

    println!("Big Bang ocorreu com sucesso! Repositorio inicializado em {:?}", repo_dir);

    Ok(())
}

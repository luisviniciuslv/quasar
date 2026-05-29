// Como funciona: monta tree, cria commit e atualiza refs/HEAD.
// Papel no codigo: encapsula a logica de commit fora da camada CLI.

use std::{fs, io};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::repository::{read_index, write_tree_from_index};
use crate::repo::objects::write_commit;
use crate::services::refs_service::{read_commit_tree, read_hash_from_file, read_head_ref};
use crate::domain::commit::CommitMeta;

// Como funciona: valida mensagem, evita commit vazio e grava commit + refs.
// Papel no codigo: ponto unico para o fluxo do comando `commit`.
pub(crate) fn run_commit(args: Vec<String>) -> io::Result<()> {
    if args.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Digite a mensagem do commit"));
    }
    let mensagem = args.join(" ");
    if mensagem.trim().is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Mensagem vazia nao e permitida"));
    }

    let entries = read_index()?;
    if entries.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Index vazio"));
    }
    let tree_hash = write_tree_from_index(&entries)?;

    let head_ref = read_head_ref()?;
    let parent_hash = if let Some(ref_path) = &head_ref {
        read_hash_from_file(ref_path)?
    } else {
        read_hash_from_file(Path::new(".quasar/HEAD"))?
    };

    if let Some(parent_hash) = &parent_hash {
        match read_commit_tree(parent_hash) {
            Ok(parent_tree) => {
                if parent_tree == tree_hash {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Nenhuma mudanca para commitar",
                    ));
                }
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound && head_ref.is_none() => {
                // Detached HEAD pode apontar para um commit ausente (ex: hash manual).
            }
            Err(err) => return Err(err),
        }
    }

    let (author, committer) = resolve_author_committer();
    let now = current_timestamp();

    let commit = CommitMeta {
        tree: tree_hash,
        parent: parent_hash.clone(),
        author,
        committer,
        message: mensagem.clone(),
        timestamp: now,
    };

    let commit_hash = write_commit(&commit)?;

    if let Some(ref_path) = &head_ref {
        if let Some(parent) = ref_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(ref_path, format!("{}\n", commit_hash))?;
    } else {
        fs::write(Path::new(".quasar/HEAD"), format!("{}\n", commit_hash))?;
    }

    let commit_hash_hex = commit_hash.to_hex();
    println!("[main {}] {}", &commit_hash_hex[..7], mensagem);

    Ok(())
}

fn resolve_author_committer() -> (String, String) {
    let name = std::env::var("QUASAR_AUTHOR_NAME")
        .or_else(|_| std::env::var("GIT_AUTHOR_NAME"))
        .or_else(|_| std::env::var("USER"))
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "Desconhecido".to_string());
    let email = std::env::var("QUASAR_AUTHOR_EMAIL")
        .or_else(|_| std::env::var("GIT_AUTHOR_EMAIL"))
        .unwrap_or_else(|_| "desconhecido@local".to_string());
    let signature = format!("{} <{}>", name, email);
    (signature.clone(), signature)
}

fn current_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{} +0000", secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use std::{fs, io};
    use std::io::Read;
    use crate::commands::bigbang::bigbang;
    use crate::services::add_service::run_add;
    use crate::domain::hash::ObjectId;

    fn with_temp_repo<F>(f: F) -> io::Result<()>
    where
        F: FnOnce(&Path) -> io::Result<()>,
    {
        let _lock = crate::test_support::lock_cwd();
        let base = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let repo_path = base.join(format!("quasar-commit-test-{}", nanos));
        fs::create_dir_all(&repo_path)?;

        let original = std::env::current_dir()?;
        std::env::set_current_dir(&repo_path)?;
        bigbang(Vec::new())?;

        let result = f(&repo_path);

        std::env::set_current_dir(original)?;
        let _ = fs::remove_dir_all(&repo_path);

        result
    }

    fn read_object_raw(hash: &ObjectId) -> io::Result<Vec<u8>> {
        let path = crate::repo::objects::object_path_for_type("commit", hash)?;
        let mut compressed = Vec::new();
        fs::File::open(path)?.read_to_end(&mut compressed)?;
        let mut decoder = flate2::read::ZlibDecoder::new(&compressed[..]);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;
        Ok(decompressed)
    }

    #[test]
    fn commit_rejects_empty_message() -> io::Result<()> {
        with_temp_repo(|_| {
            let err = run_commit(vec![" ".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_rejects_empty_index() -> io::Result<()> {
        with_temp_repo(|_| {
            let err = run_commit(vec!["msg".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_updates_head_ref() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["msg".to_string()])?;

            let head_ref = read_head_ref()?;
            let ref_path = head_ref.expect("HEAD simbolico esperado");
            let hash = fs::read_to_string(ref_path)?;
            let hash = hash.trim();
            assert_eq!(hash.len(), 40);
            let obj_id = ObjectId::from_hex(hash).unwrap();

            let raw = read_object_raw(&obj_id)?;
            let raw_text = String::from_utf8_lossy(&raw);
            assert!(raw_text.contains("author "));
            assert!(raw_text.contains("committer "));
            assert!(raw_text.contains("+0000"));
            Ok(())
        })
    }

    #[test]
    fn commit_updates_detached_head() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            run_add(vec!["a.txt".to_string()])?;

            let detached = "0".repeat(40);
            fs::write(Path::new(".quasar/HEAD"), format!("{}\n", detached))?;

            run_commit(vec!["msg".to_string()])?;
            let head = fs::read_to_string(Path::new(".quasar/HEAD"))?;
            let new_hash = head.trim();
            assert_eq!(new_hash.len(), 40);
            assert_ne!(new_hash, detached);
            Ok(())
        })
    }

    #[test]
    fn commit_rejects_no_changes() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["first".to_string()])?;

            let err = run_commit(vec!["second".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_writes_parent_hash() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["first".to_string()])?;

            fs::write("b.txt", b"world")?;
            run_add(vec!["b.txt".to_string()])?;
            run_commit(vec!["second".to_string()])?;

            let head_ref = read_head_ref()?.expect("HEAD simbolico esperado");
            let head_hash = fs::read_to_string(head_ref)?;
            let head_hash = head_hash.trim();
            let obj_id = ObjectId::from_hex(head_hash).unwrap();
            let raw = read_object_raw(&obj_id)?;
            let raw_text = String::from_utf8_lossy(&raw);
            assert!(raw_text.contains("parent "));
            Ok(())
        })
    }
}

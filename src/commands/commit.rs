use std::{fs, io};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use crate::repository::{read_index, write_tree_from_index};
use crate::utils::{gravar_objeto, ler_objeto};

pub fn commit(args: Vec<String>) -> io::Result<()> {
    if args.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Digite a mensagem do commit"));
    }
    let mensagem = args.join(" ");
    if mensagem.trim().is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Mensagem vazia nao e permitida"));
    }

    // 1. Criar o objeto Tree a partir do index binario
    let entries = read_index()?;
    if entries.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Index vazio"));
    }
    let tree_hash = write_tree_from_index(&entries)?;

    // 2. Descobrir o Commit Pai
    // Para o historico funcionar, precisamos do hash de 40 caracteres do commit anterior.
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

    // 3. Criar o objeto Commit
    // Um commit e um arquivo de texto que aponta para a Tree, para o Pai, e tem a mensagem.
    let parent_line = parent_hash
        .as_ref()
        .map(|hash| format!("parent {}\n", hash))
        .unwrap_or_default();

    let conteudo_commit = format!(
        "tree {}\n{}author {} {}\ncommitter {} {}\n\n{}\n",
        tree_hash,
        parent_line,
        author,
        now,
        committer,
        now,
        mensagem
    );

    // Comprime e salva o Commit
    let commit_hash = gravar_objeto("commit", conteudo_commit.as_bytes())?;

    // 4. Atualizar a cabeca (branch ou HEAD destacado)
    if let Some(ref_path) = &head_ref {
        if let Some(parent) = ref_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(ref_path, format!("{}\n", commit_hash))?;
    } else {
        fs::write(Path::new(".quasar/HEAD"), format!("{}\n", commit_hash))?;
    }

    println!("[main {}] {}", &commit_hash[..7], mensagem);

    Ok(())
}

pub(crate) fn read_head_ref() -> io::Result<Option<PathBuf>> {
    let head_path = Path::new(".quasar/HEAD");
    if !head_path.exists() {
        return Ok(None);
    }
    let head = fs::read_to_string(head_path)?;
    let head = head.trim();
    if let Some(rest) = head.strip_prefix("ref:") {
        let ref_path = rest.trim();
        if !is_valid_ref_path(ref_path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HEAD com ref invalida",
            ));
        }
        return Ok(Some(Path::new(".quasar").join(ref_path)));
    }
    Ok(None)
}

pub(crate) fn read_hash_from_file(path: &Path) -> io::Result<Option<String>> {
    if !path.exists() {
        return Ok(None);
    }
    let conteudo = fs::read_to_string(path)?;
    let hash = conteudo.trim();
    if hash.is_empty() {
        return Ok(None);
    }
    if !is_hash_hex(hash) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Hash invalido"));
    }
    Ok(Some(hash.to_string()))
}

pub(crate) fn read_commit_tree(hash: &str) -> io::Result<String> {
    let data = ler_objeto(hash)?;
    let null_pos = data
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"))?;

    let header = String::from_utf8_lossy(&data[..null_pos]);
    let size_str = header
        .strip_prefix("commit ")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"))?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"))?;
    let body = &data[null_pos + 1..];
    if body.len() != declared {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"));
    }

    for line in String::from_utf8_lossy(body).lines() {
        if let Some(tree_hash) = line.strip_prefix("tree ") {
            if is_hash_hex(tree_hash) {
                return Ok(tree_hash.to_string());
            }
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"));
        }
    }

    Err(io::Error::new(io::ErrorKind::InvalidData, "Commit invalido"))
}

pub(crate) fn is_hash_hex(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_valid_ref_path(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }

    let path = Path::new(value);
    !path.components().any(|component| {
        matches!(
            component,
            std::path::Component::Prefix(_)
                | std::path::Component::RootDir
                | std::path::Component::ParentDir
        )
    })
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
    use crate::commands::add::add;
    use crate::commands::bigbang::bigbang;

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

    fn read_object_raw(hash_hex: &str) -> io::Result<Vec<u8>> {
        let (dir_name, file_name) = hash_hex.split_at(2);
        let path = Path::new(".quasar/objects").join(dir_name).join(file_name);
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
            let err = commit(vec![" ".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_rejects_empty_index() -> io::Result<()> {
        with_temp_repo(|_| {
            let err = commit(vec!["msg".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_updates_head_ref() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            add(vec!["a.txt".to_string()])?;
            commit(vec!["msg".to_string()])?;

            let head_ref = read_head_ref()?;
            let ref_path = head_ref.expect("HEAD simbólico esperado");
            let hash = fs::read_to_string(ref_path)?;
            let hash = hash.trim();
            assert_eq!(hash.len(), 40);

            let raw = read_object_raw(hash)?;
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
            add(vec!["a.txt".to_string()])?;

            let detached = "0".repeat(40);
            fs::write(Path::new(".quasar/HEAD"), format!("{}\n", detached))?;

            commit(vec!["msg".to_string()])?;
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
            add(vec!["a.txt".to_string()])?;
            commit(vec!["first".to_string()])?;

            let err = commit(vec!["second".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            Ok(())
        })
    }

    #[test]
    fn commit_writes_parent_hash() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            add(vec!["a.txt".to_string()])?;
            commit(vec!["first".to_string()])?;

            fs::write("b.txt", b"world")?;
            add(vec!["b.txt".to_string()])?;
            commit(vec!["second".to_string()])?;

            let head_ref = read_head_ref()?.expect("HEAD simbólico esperado");
            let head_hash = fs::read_to_string(head_ref)?;
            let head_hash = head_hash.trim();
            let raw = read_object_raw(head_hash)?;
            let raw_text = String::from_utf8_lossy(&raw);
            assert!(raw_text.contains("parent "));
            Ok(())
        })
    }
}

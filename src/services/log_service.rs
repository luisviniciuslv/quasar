// Como funciona: percorre a cadeia de commits a partir do HEAD e imprime o historico.
// Papel no codigo: concentra a logica do comando `log` fora da camada CLI.

use std::collections::HashSet;
use std::io;
use crate::domain::commit::CommitMeta;
use crate::domain::hash::ObjectId;
use crate::domain::tree::short_hash;
use crate::services::refs_service::{read_commit, read_head_commit, read_head_ref};

pub(crate) fn run_log(args: Vec<String>) -> io::Result<()> {
    let mut oneline = false;
    let mut limit: Option<usize> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--oneline" => {
                oneline = true;
                i += 1;
            }
            "-n" | "--limit" => {
                let value = args.get(i + 1).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "Use: quasar log [--oneline] [-n <quantidade>]",
                    )
                })?;
                let parsed: usize = value.parse().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidInput, "Limite de log invalido")
                })?;
                limit = Some(parsed);
                i += 2;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Use: quasar log [--oneline] [-n <quantidade>]",
                ));
            }
        }
    }

    let head_commit = match read_head_commit()? {
        Some(id) => id,
        None => {
            println!("Nenhum commit encontrado");
            return Ok(());
        }
    };

    let head_label = match read_head_ref()? {
        Some(ref_path) => {
            let name = ref_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "HEAD".to_string());
            format!("HEAD -> {}", name)
        }
        None => "HEAD (detached)".to_string(),
    };

    let history = collect_commit_history(head_commit)?;
    let max_items = limit.unwrap_or(history.len());

    for (idx, (id, meta)) in history.into_iter().take(max_items).enumerate() {
        let hex = id.to_hex();
        let decoration = if idx == 0 {
            format!(" ({})", head_label)
        } else {
            String::new()
        };

        if oneline {
            println!("{}{} {}", short_hash(&hex), decoration, meta.message);
        } else {
            println!("commit {}{}", hex, decoration);
            println!("Author: {}", meta.author);
            println!("Date:   {}", meta.timestamp);
            println!();
            println!("    {}", meta.message);
            println!();
        }
    }

    Ok(())
}

pub(crate) fn collect_commit_history(start: ObjectId) -> io::Result<Vec<(ObjectId, CommitMeta)>> {
    let mut history = Vec::new();
    let mut visited = HashSet::new();
    let mut current = Some(start);

    while let Some(commit_id) = current {
        if !visited.insert(commit_id) {
            break;
        }
        let meta = read_commit(&commit_id)?;
        let next = meta.parent;
        history.push((commit_id, meta));
        current = next;
    }

    Ok(history)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{SystemTime, UNIX_EPOCH};
    use crate::commands::bigbang::bigbang;
    use crate::services::add_service::run_add;
    use crate::services::commit_service::run_commit;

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
        let repo_path = base.join(format!("quasar-log-test-{}", nanos));
        fs::create_dir_all(&repo_path)?;

        let original = std::env::current_dir()?;
        std::env::set_current_dir(&repo_path)?;
        bigbang(Vec::new())?;

        let result = f(&repo_path);

        std::env::set_current_dir(original)?;
        let _ = fs::remove_dir_all(&repo_path);

        result
    }

    #[test]
    fn collect_history_returns_commits_newest_first() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"v1")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["primeiro checkpoint".to_string()])?;

            fs::write("a.txt", b"v2")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["segundo checkpoint".to_string()])?;

            let head = read_head_commit()?.expect("HEAD esperado");
            let history = collect_commit_history(head)?;
            assert_eq!(history.len(), 2);
            assert_eq!(history[0].1.message, "segundo checkpoint");
            assert_eq!(history[1].1.message, "primeiro checkpoint");
            assert_eq!(history[0].1.parent, Some(history[1].0));
            assert_eq!(history[1].1.parent, None);
            Ok(())
        })
    }
}

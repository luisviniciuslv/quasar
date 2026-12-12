// Como funciona: compara HEAD, index e working tree para resumir o estado do repositorio.
// Papel no codigo: concentra a logica do comando `status` fora da camada CLI.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use crate::domain::hash::ObjectId;
use crate::domain::tree::short_hash;
use crate::repository::read_index;
use crate::services::convert_service::{collect_tree_files, compute_file_blob_hash, TreeFile};
use crate::services::ignore_service::IgnoreMatcher;
use crate::services::refs_service::{read_commit, read_head_commit, read_head_ref};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct StatusReport {
    pub(crate) head_summary: String,
    pub(crate) has_commits: bool,
    pub(crate) staged_added: Vec<String>,
    pub(crate) staged_modified: Vec<String>,
    pub(crate) staged_deleted: Vec<String>,
    pub(crate) unstaged_modified: Vec<String>,
    pub(crate) unstaged_deleted: Vec<String>,
    pub(crate) untracked: Vec<String>,
}

impl StatusReport {
    pub(crate) fn is_clean(&self) -> bool {
        self.staged_added.is_empty()
            && self.staged_modified.is_empty()
            && self.staged_deleted.is_empty()
            && self.unstaged_modified.is_empty()
            && self.unstaged_deleted.is_empty()
            && self.untracked.is_empty()
    }
}

pub(crate) fn run_status(args: Vec<String>) -> io::Result<()> {
    if !args.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use: quasar status",
        ));
    }

    let report = compute_status()?;
    print_status(&report);
    Ok(())
}

pub(crate) fn compute_status() -> io::Result<StatusReport> {
    let repo_root = std::env::current_dir()?.canonicalize()?;
    let ignore = IgnoreMatcher::new(&repo_root)?;
    let index_entries = read_index()?;

    let head_ref = read_head_ref()?;
    let head_commit = read_head_commit()?;

    let head_summary = match (&head_ref, &head_commit) {
        (Some(ref_path), _) => {
            let name = ref_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "main".to_string());
            format!("Na branch {}", name)
        }
        (None, Some(commit_id)) => {
            format!("HEAD detached em {}", short_hash(&commit_id.to_hex()))
        }
        (None, None) => "HEAD sem referencia".to_string(),
    };

    let mut head_files: BTreeMap<String, TreeFile> = BTreeMap::new();
    if let Some(commit_id) = head_commit {
        let meta = read_commit(&commit_id)?;
        collect_tree_files(&meta.tree, "", &mut head_files)?;
    }

    let mut index_map: BTreeMap<String, (u32, ObjectId)> = BTreeMap::new();
    for entry in &index_entries {
        index_map.insert(entry.path.clone(), (entry.mode, entry.hash));
    }

    let mut report = StatusReport {
        head_summary,
        has_commits: head_commit.is_some(),
        ..Default::default()
    };

    // 1. Comparacao HEAD vs Index (mudancas prontas para commit).
    for (path, (idx_mode, idx_hash)) in &index_map {
        match head_files.get(path) {
            None => report.staged_added.push(path.clone()),
            Some(head_file) => {
                if head_file.hash != *idx_hash || head_file.mode != *idx_mode {
                    report.staged_modified.push(path.clone());
                }
            }
        }
    }
    for path in head_files.keys() {
        if !index_map.contains_key(path) {
            report.staged_deleted.push(path.clone());
        }
    }

    // 2. Comparacao Index vs Working Tree (mudancas ainda nao adicionadas).
    for (path, (_idx_mode, idx_hash)) in &index_map {
        let full_path = repo_root.join(path);
        if !full_path.exists() {
            report.unstaged_deleted.push(path.clone());
            continue;
        }
        let working_hash = compute_file_blob_hash(&full_path)?;
        if working_hash != *idx_hash {
            report.unstaged_modified.push(path.clone());
        }
    }

    // 3. Arquivos nao rastreados (respeitando .quasarignore).
    let tracked: HashSet<String> = index_map.keys().cloned().collect();
    collect_untracked(&repo_root, &repo_root, &ignore, &tracked, &mut report.untracked)?;
    report.untracked.sort();

    Ok(report)
}

fn print_status(report: &StatusReport) {
    println!("{}", report.head_summary);
    if !report.has_commits {
        println!("Ainda nao ha commits");
    }

    let has_staged = !report.staged_added.is_empty()
        || !report.staged_modified.is_empty()
        || !report.staged_deleted.is_empty();
    if has_staged {
        println!("\nMudancas prontas para commit (no index):");
        for path in &report.staged_added {
            println!("  novo arquivo: {}", path);
        }
        for path in &report.staged_modified {
            println!("  modificado:   {}", path);
        }
        for path in &report.staged_deleted {
            println!("  removido:     {}", path);
        }
    }

    let has_unstaged = !report.unstaged_modified.is_empty() || !report.unstaged_deleted.is_empty();
    if has_unstaged {
        println!("\nMudancas nao adicionadas ao index:");
        for path in &report.unstaged_modified {
            println!("  modificado:   {}", path);
        }
        for path in &report.unstaged_deleted {
            println!("  removido:     {}", path);
        }
    }

    if !report.untracked.is_empty() {
        println!("\nArquivos nao rastreados:");
        for path in &report.untracked {
            println!("  {}", path);
        }
    }

    if report.is_clean() {
        println!("\nNada para commitar, diretorio de trabalho limpo");
    }
}

fn collect_untracked(
    repo_root: &Path,
    dir: &Path,
    ignore: &IgnoreMatcher,
    tracked: &HashSet<String>,
    out: &mut Vec<String>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;

        if metadata.is_dir() {
            if ignore.is_ignored(repo_root, &path, true) {
                continue;
            }
            collect_untracked(repo_root, &path, ignore, tracked, out)?;
            continue;
        }

        if !metadata.is_file() {
            continue;
        }

        if ignore.is_ignored(repo_root, &path, false) {
            continue;
        }

        let rel = path.strip_prefix(repo_root).unwrap_or(&path);
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !tracked.contains(&rel) {
            out.push(rel);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let repo_path = base.join(format!("quasar-status-test-{}", nanos));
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
    fn status_classifies_staged_unstaged_and_untracked() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("base.txt", b"v1")?;
            fs::write("remove_me.txt", b"bye")?;
            run_add(vec![".".to_string()])?;
            run_commit(vec!["inicial".to_string()])?;

            // Staged: novo, modificado e removido
            fs::write("staged_new.txt", b"novo")?;
            fs::write("base.txt", b"v2")?;
            fs::remove_file("remove_me.txt")?;
            run_add(vec!["-u".to_string()])?;
            run_add(vec!["staged_new.txt".to_string(), "base.txt".to_string()])?;

            // Unstaged: modifica base.txt novamente depois do add
            fs::write("base.txt", b"v3-unstaged")?;

            // Untracked + ignorado
            fs::write("untracked.txt", b"solto")?;
            fs::write(".quasarignore", b"*.log\n")?;
            fs::write("skip.log", b"ignorado")?;

            let report = compute_status()?;
            assert!(report.has_commits);
            assert_eq!(report.head_summary, "Na branch main");
            assert_eq!(report.staged_added, vec!["staged_new.txt"]);
            assert_eq!(report.staged_modified, vec!["base.txt"]);
            assert_eq!(report.staged_deleted, vec!["remove_me.txt"]);
            assert_eq!(report.unstaged_modified, vec!["base.txt"]);
            assert!(report.unstaged_deleted.is_empty());
            assert_eq!(report.untracked, vec!["untracked.txt"]);
            Ok(())
        })
    }
}

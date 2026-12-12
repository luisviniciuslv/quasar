// Como funciona: restaura working tree, index e HEAD para um commit alvo com verificacoes de seguranca.
// Papel no codigo: concentra a logica do comando `convert` fora da camada CLI.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use sha1::{Digest, Sha1};
use crate::domain::blob::build_blob_header;
use crate::domain::commit::CommitMeta;
use crate::domain::hash::ObjectId;
use crate::domain::index::IndexEntry;
use crate::domain::object::split_object;
use crate::domain::tree::{parse_tree_entries, short_hash};
use crate::repo::objects::ler_objeto;
use crate::repository::{index_entry_from_path, read_index, write_index};
use crate::services::error_map::domain_error_to_io;
use crate::services::ignore_service::is_internal_quasar_path;
use crate::services::log_service::collect_commit_history;
use crate::services::refs_service::{
    list_branch_refs, read_commit, read_head_commit, resolve_branch_ref, resolve_commit_prefix,
};

struct ConvertTarget {
    commit_id: ObjectId,
    branch_ref: Option<String>,
    meta: CommitMeta,
}

#[derive(Clone, Debug)]
pub(crate) struct TreeFile {
    pub(crate) mode: u32,
    pub(crate) hash: ObjectId,
}

pub(crate) fn run_convert(args: Vec<String>) -> io::Result<()> {
    let mut force = false;
    let mut query_parts = Vec::new();

    for arg in args {
        match arg.as_str() {
            "-f" | "--force" => force = true,
            _ => query_parts.push(arg),
        }
    }

    let query = query_parts.join(" ");
    let query = query.trim();
    if query.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use: quasar convert [--force] <commit_id ou nome>",
        ));
    }

    let repo_root = std::env::current_dir()?.canonicalize()?;
    let target = resolve_target(query)?;

    let mut target_files = BTreeMap::new();
    collect_tree_files(&target.meta.tree, "", &mut target_files)?;

    let current_index = read_index()?;
    let tracked_paths: HashSet<String> = current_index.iter().map(|e| e.path.clone()).collect();

    if !force {
        ensure_clean_index_vs_head(&current_index)?;
        ensure_clean_working_tree(&repo_root, &current_index)?;
        ensure_no_untracked_collisions(&repo_root, &target_files, &tracked_paths)?;
    }

    // Remove arquivos rastreados que nao existem no commit alvo (sem tocar em untracked/ignorados).
    for entry in &current_index {
        if target_files.contains_key(&entry.path) {
            continue;
        }
        if !is_safe_repo_rel_path(&entry.path) {
            continue;
        }
        let full_path = repo_root.join(&entry.path);
        if full_path.is_file() {
            clear_readonly_if_needed(&full_path)?;
            fs::remove_file(&full_path)?;
            prune_empty_parent_dirs(&repo_root, full_path.parent());
        }
    }

    // Restaura arquivos do commit alvo e reconstroi o index.
    let mut new_index = Vec::with_capacity(target_files.len());
    for (rel_path, tree_file) in &target_files {
        let blob_bytes = read_blob_bytes(&tree_file.hash)?;
        let full_path = repo_root.join(rel_path);

        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if full_path.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Nao foi possivel restaurar '{}': existe um diretorio nesse caminho", rel_path),
            ));
        }
        if full_path.exists() {
            clear_readonly_if_needed(&full_path)?;
        }

        fs::write(&full_path, &blob_bytes)?;
        apply_file_mode(&full_path, tree_file.mode)?;

        let mut entry = index_entry_from_path(&repo_root, &full_path, tree_file.hash)?;
        entry.path = rel_path.clone();
        entry.mode = tree_file.mode;
        new_index.push(entry);
    }

    write_index(&new_index)?;

    if let Some(ref_path) = &target.branch_ref {
        fs::write(Path::new(".quasar/HEAD"), format!("ref: {}\n", ref_path))?;
        println!(
            "Convertido para branch '{}' ({}) - {}",
            query,
            short_hash(&target.commit_id.to_hex()),
            target.meta.message
        );
    } else {
        fs::write(
            Path::new(".quasar/HEAD"),
            format!("{}\n", target.commit_id.to_hex()),
        )?;
        println!(
            "Convertido para checkpoint {} (HEAD detached) - {}",
            short_hash(&target.commit_id.to_hex()),
            target.meta.message
        );
    }

    Ok(())
}

fn resolve_target(query: &str) -> io::Result<ConvertTarget> {
    // 1. Tenta resolver como nome de branch (ex.: `main`).
    if let Some((ref_path, commit_id)) = resolve_branch_ref(query)? {
        let meta = read_commit(&commit_id)?;
        return Ok(ConvertTarget {
            commit_id,
            branch_ref: Some(ref_path),
            meta,
        });
    }

    // 2. Tenta resolver como hash completo ou prefixo curto de commit.
    if let Some(commit_id) = resolve_commit_prefix(query)? {
        let meta = read_commit(&commit_id)?;
        return Ok(ConvertTarget {
            commit_id,
            branch_ref: None,
            meta,
        });
    }

    // 3. Tenta resolver por nome/mensagem exata do commit no historico alcancavel.
    let mut visited = HashSet::new();
    let mut matches: Vec<(ObjectId, CommitMeta)> = Vec::new();
    let mut roots = Vec::new();

    if let Some(head_id) = read_head_commit()? {
        roots.push(head_id);
    }
    for (_name, branch_id) in list_branch_refs()? {
        roots.push(branch_id);
    }

    for root in roots {
        for (id, meta) in collect_commit_history(root)? {
            if !visited.insert(id) {
                continue;
            }
            if meta.message.trim() == query {
                matches.push((id, meta));
            }
        }
    }

    match matches.len() {
        0 => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("Commit '{}' nao encontrado", query),
        )),
        1 => {
            let (commit_id, meta) = matches.remove(0);
            Ok(ConvertTarget {
                commit_id,
                branch_ref: None,
                meta,
            })
        }
        _ => {
            let ids: Vec<String> = matches
                .iter()
                .map(|(id, _)| short_hash(&id.to_hex()))
                .collect();
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Mais de um commit possui a mensagem '{}': {}. Use o ID do commit",
                    query,
                    ids.join(", ")
                ),
            ))
        }
    }
}

pub(crate) fn collect_tree_files(
    tree_id: &ObjectId,
    prefix: &str,
    out: &mut BTreeMap<String, TreeFile>,
) -> io::Result<()> {
    let data = ler_objeto(tree_id)?;
    let (obj_type, body) = split_object(&data).map_err(domain_error_to_io)?;
    if obj_type != "tree" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Objeto nao e tree",
        ));
    }

    let entries = parse_tree_entries(body).map_err(domain_error_to_io)?;
    for entry in entries {
        if !is_safe_entry_name(&entry.name) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Caminho inseguro na tree: '{}'", entry.name),
            ));
        }
        let rel_path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{}/{}", prefix, entry.name)
        };
        if !is_safe_repo_rel_path(&rel_path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Caminho protegido ou invalido na tree: '{}'", rel_path),
            ));
        }

        if entry.is_tree {
            collect_tree_files(&entry.hash, &rel_path, out)?;
        } else {
            out.insert(
                rel_path,
                TreeFile {
                    mode: entry.mode,
                    hash: entry.hash,
                },
            );
        }
    }

    Ok(())
}

fn ensure_clean_index_vs_head(index: &[IndexEntry]) -> io::Result<()> {
    let Some(head_id) = read_head_commit()? else {
        if !index.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Existem arquivos no index ainda nao commitados. Faca commit antes ou use --force",
            ));
        }
        return Ok(());
    };

    let head_commit = read_commit(&head_id)?;
    let mut head_files = BTreeMap::new();
    collect_tree_files(&head_commit.tree, "", &mut head_files)?;

    if head_files.len() != index.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Existem mudancas no index nao commitadas. Faca commit antes ou use --force",
        ));
    }

    for entry in index {
        match head_files.get(&entry.path) {
            Some(head_file) if head_file.hash == entry.hash => {}
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Existem mudancas no index nao commitadas em '{}'. Faca commit antes ou use --force",
                        entry.path
                    ),
                ));
            }
        }
    }

    Ok(())
}

fn ensure_clean_working_tree(repo_root: &Path, index: &[IndexEntry]) -> io::Result<()> {
    for entry in index {
        let full_path = repo_root.join(&entry.path);
        if !full_path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Arquivo rastreado '{}' foi removido localmente. Faca commit antes ou use --force",
                    entry.path
                ),
            ));
        }
        let working_hash = compute_file_blob_hash(&full_path)?;
        if working_hash != entry.hash {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Existem alteracoes locais nao commitadas em '{}'. Faca commit antes ou use --force",
                    entry.path
                ),
            ));
        }
    }
    Ok(())
}

fn ensure_no_untracked_collisions(
    repo_root: &Path,
    target_files: &BTreeMap<String, TreeFile>,
    tracked_paths: &HashSet<String>,
) -> io::Result<()> {
    for rel_path in target_files.keys() {
        if tracked_paths.contains(rel_path) {
            continue;
        }
        let full_path = repo_root.join(rel_path);
        if full_path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "O arquivo local nao rastreado '{}' seria sobrescrito. Mova/remova o arquivo ou use --force",
                    rel_path
                ),
            ));
        }
    }
    Ok(())
}

pub(crate) fn compute_file_blob_hash(path: &Path) -> io::Result<ObjectId> {
    let size = fs::metadata(path)?.len();
    let header = build_blob_header(size);

    let mut hasher = Sha1::new();
    hasher.update(header.as_bytes());

    let file = fs::File::open(path)?;
    let mut reader = BufReader::new(file);
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    let hash_bytes: [u8; 20] = hasher.finalize().into();
    Ok(ObjectId::from_bytes(hash_bytes))
}

fn read_blob_bytes(hash: &ObjectId) -> io::Result<Vec<u8>> {
    let data = ler_objeto(hash)?;
    let (obj_type, body) = split_object(&data).map_err(domain_error_to_io)?;
    if obj_type != "blob" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Objeto nao e blob",
        ));
    }
    Ok(body.to_vec())
}

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

fn is_safe_repo_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    if is_internal_quasar_path(rel) {
        return false;
    }
    let path = Path::new(rel);
    !path.components().any(|c| {
        matches!(
            c,
            Component::Prefix(_) | Component::RootDir | Component::ParentDir | Component::CurDir
        )
    })
}

fn clear_readonly_if_needed(path: &Path) -> io::Result<()> {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            fs::set_permissions(path, perms)?;
        }
    }
    Ok(())
}

fn apply_file_mode(path: &Path, mode: u32) -> io::Result<()> {
    let meta = fs::metadata(path)?;
    let mut perms = meta.permissions();
    perms.set_readonly(mode == 0o100444);
    fs::set_permissions(path, perms)
}

fn prune_empty_parent_dirs(repo_root: &Path, start: Option<&Path>) {
    let mut current: Option<PathBuf> = start.map(Path::to_path_buf);
    while let Some(dir) = current {
        if dir == repo_root || !dir.starts_with(repo_root) {
            break;
        }
        if let Ok(rel) = dir.strip_prefix(repo_root) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if is_internal_quasar_path(&rel_str) {
                break;
            }
        }
        let is_empty = match fs::read_dir(&dir) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => false,
        };
        if !is_empty {
            break;
        }
        if fs::remove_dir(&dir).is_err() {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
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
        let repo_path = base.join(format!("quasar-convert-test-{}", nanos));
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
    fn convert_restores_checkpoint_by_name_and_returns_to_main() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"versao 1")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["checkpoint 1".to_string()])?;

            fs::create_dir_all("sub")?;
            fs::write("a.txt", b"versao 2")?;
            fs::write("sub/b.txt", b"novo arquivo")?;
            run_add(vec![".".to_string()])?;
            run_commit(vec!["checkpoint 2".to_string()])?;

            // Arquivo ignorado e arquivo untracked devem permanecer intactos.
            fs::write(".quasarignore", "*.log\n")?;
            fs::write("app.log", b"log local")?;
            fs::write("notas.txt", b"nao rastreado")?;

            // Volta pelo nome/mensagem do commit.
            run_convert(vec!["checkpoint 1".to_string()])?;

            assert_eq!(fs::read_to_string("a.txt")?, "versao 1");
            assert!(!Path::new("sub/b.txt").exists());
            assert!(!Path::new("sub").exists());
            assert_eq!(fs::read_to_string("app.log")?, "log local");
            assert_eq!(fs::read_to_string("notas.txt")?, "nao rastreado");

            // Volta para a ponta da branch `main`.
            run_convert(vec!["main".to_string()])?;
            assert_eq!(fs::read_to_string("a.txt")?, "versao 2");
            assert_eq!(fs::read_to_string("sub/b.txt")?, "novo arquivo");
            assert_eq!(fs::read_to_string("app.log")?, "log local");
            assert_eq!(fs::read_to_string("notas.txt")?, "nao rastreado");
            Ok(())
        })
    }

    #[test]
    fn convert_resolves_short_commit_id() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"v1")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["v1".to_string()])?;
            let first_id = read_head_commit()?.expect("commit 1");

            fs::write("a.txt", b"v2")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["v2".to_string()])?;

            let short_id = first_id.to_hex()[..7].to_string();
            run_convert(vec![short_id])?;

            assert_eq!(fs::read_to_string("a.txt")?, "v1");
            assert_eq!(read_head_commit()?, Some(first_id));
            Ok(())
        })
    }

    #[test]
    fn convert_blocks_dirty_working_tree_unless_forced() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"v1")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["v1".to_string()])?;

            fs::write("a.txt", b"v2")?;
            run_add(vec!["a.txt".to_string()])?;
            run_commit(vec!["v2".to_string()])?;

            // Modifica sem commitar.
            fs::write("a.txt", b"modificado local")?;
            let err = run_convert(vec!["v1".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
            assert_eq!(fs::read_to_string("a.txt")?, "modificado local");

            // Com --force, permite restaurar.
            run_convert(vec!["--force".to_string(), "v1".to_string()])?;
            assert_eq!(fs::read_to_string("a.txt")?, "v1");
            Ok(())
        })
    }

    #[test]
    fn convert_blocks_untracked_file_collision_unless_forced() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"v1")?;
            fs::write("extra.txt", b"do commit 1")?;
            run_add(vec![".".to_string()])?;
            run_commit(vec!["v1".to_string()])?;

            fs::remove_file("extra.txt")?;
            run_add(vec!["-u".to_string()])?;
            run_commit(vec!["v2".to_string()])?;

            // Cria um arquivo untracked no mesmo caminho de `extra.txt`.
            fs::write("extra.txt", b"arquivo local importante")?;
            let err = run_convert(vec!["v1".to_string()]).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
            assert_eq!(fs::read_to_string("extra.txt")?, "arquivo local importante");

            // Com --force, sobrescreve com o do commit.
            run_convert(vec!["--force".to_string(), "v1".to_string()])?;
            assert_eq!(fs::read_to_string("extra.txt")?, "do commit 1");
            Ok(())
        })
    }
}

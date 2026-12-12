// Como funciona: valida e resolve refs/HEAD e commits, separando regras de refs do IO bruto.
// Papel no codigo: centraliza leitura/validacao de refs e commits para os services.

use std::collections::HashSet;
use std::{fs, io};
use std::path::{Path, PathBuf};
use crate::repo::objects::{ler_objeto, object_base_dir};
use crate::domain::commit::{CommitMeta, parse_commit_content};
use crate::domain::hash::ObjectId;
use crate::domain::object::split_object;
use crate::domain::error::DomainError;
use crate::services::error_map::domain_error_to_io;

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
            return Err(domain_error_to_io(DomainError::InvalidRef));
        }
        return Ok(Some(Path::new(".quasar").join(ref_path)));
    }
    Ok(None)
}

pub(crate) fn read_head_commit() -> io::Result<Option<ObjectId>> {
    let head_ref = read_head_ref()?;
    if let Some(ref_path) = &head_ref {
        read_hash_from_file(ref_path)
    } else {
        read_hash_from_file(Path::new(".quasar/HEAD"))
    }
}

pub(crate) fn read_hash_from_file(path: &Path) -> io::Result<Option<ObjectId>> {
    if !path.exists() {
        return Ok(None);
    }
    let conteudo = fs::read_to_string(path)?;
    let hash = conteudo.trim();
    if hash.is_empty() {
        return Ok(None);
    }
    let obj_id = ObjectId::from_hex(hash).map_err(domain_error_to_io)?;
    Ok(Some(obj_id))
}

pub(crate) fn read_commit(hash: &ObjectId) -> io::Result<CommitMeta> {
    let data = ler_objeto(hash)?;
    let (obj_type, body) = split_object(&data).map_err(|_| domain_error_to_io(DomainError::InvalidCommit))?;
    if obj_type != "commit" {
        return Err(domain_error_to_io(DomainError::InvalidCommit));
    }
    parse_commit_content(body).map_err(domain_error_to_io)
}

pub(crate) fn read_commit_tree(hash: &ObjectId) -> io::Result<ObjectId> {
    Ok(read_commit(hash)?.tree)
}

pub(crate) fn resolve_branch_ref(name: &str) -> io::Result<Option<(String, ObjectId)>> {
    if !is_valid_ref_path(name) {
        return Ok(None);
    }
    let rel_ref = format!("refs/heads/{}", name);
    let full_path = Path::new(".quasar").join(&rel_ref);
    if let Some(hash) = read_hash_from_file(&full_path)? {
        return Ok(Some((rel_ref, hash)));
    }
    Ok(None)
}

pub(crate) fn list_branch_refs() -> io::Result<Vec<(String, ObjectId)>> {
    let heads_dir = Path::new(".quasar/refs/heads");
    if !heads_dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    collect_refs_recursive(heads_dir, heads_dir, &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn collect_refs_recursive(
    base: &Path,
    dir: &Path,
    out: &mut Vec<(String, ObjectId)>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_refs_recursive(base, &path, out)?;
        } else if path.is_file() {
            if let Some(hash) = read_hash_from_file(&path)? {
                let rel = path.strip_prefix(base).unwrap_or(&path);
                let name = rel.to_string_lossy().replace('\\', "/");
                out.push((name, hash));
            }
        }
    }
    Ok(())
}

pub(crate) fn resolve_commit_prefix(prefix: &str) -> io::Result<Option<ObjectId>> {
    let trimmed = prefix.trim().to_ascii_lowercase();
    if trimmed.len() < 4 || trimmed.len() > 40 || !trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(None);
    }

    if trimmed.len() == 40 {
        let obj_id = ObjectId::from_hex(&trimmed).map_err(domain_error_to_io)?;
        return match read_commit(&obj_id) {
            Ok(_) => Ok(Some(obj_id)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        };
    }

    let (dir_prefix, file_prefix) = trimmed.split_at(2);
    let mut matches = HashSet::new();

    let commits_dir = object_base_dir("commit")?.join(dir_prefix);
    scan_commit_prefix_dir(&commits_dir, dir_prefix, file_prefix, &mut matches)?;

    let legacy_dir = Path::new(".quasar/objects").join(dir_prefix);
    scan_commit_prefix_dir(&legacy_dir, dir_prefix, file_prefix, &mut matches)?;

    let mut list: Vec<ObjectId> = matches.into_iter().collect();
    list.sort_by_key(|id| id.to_hex());

    match list.len() {
        0 => Ok(None),
        1 => Ok(Some(list[0])),
        _ => {
            let candidates: Vec<String> = list
                .iter()
                .map(|id| id.to_hex()[..7].to_string())
                .collect();
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Prefixo '{}' e ambiguo entre os commits: {}",
                    prefix,
                    candidates.join(", ")
                ),
            ))
        }
    }
}

fn scan_commit_prefix_dir(
    dir: &Path,
    dir_prefix: &str,
    file_prefix: &str,
    matches: &mut HashSet<ObjectId>,
) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if !entry.path().is_file() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !file_name.starts_with(file_prefix) {
            continue;
        }
        let full_hex = format!("{}{}", dir_prefix, file_name);
        if let Ok(obj_id) = ObjectId::from_hex(&full_hex) {
            if read_commit(&obj_id).is_ok() {
                matches.insert(obj_id);
            }
        }
    }
    Ok(())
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

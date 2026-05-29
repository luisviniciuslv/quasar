// Como funciona: valida e resolve refs/HEAD, separando regras de refs do IO bruto.
// Papel no codigo: centraliza leitura/validacao de refs para os services.

use std::{fs, io};
use std::path::{Path, PathBuf};
use crate::repo::objects::ler_objeto;
use crate::domain::hash::ObjectId;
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

pub(crate) fn read_commit_tree(hash: &ObjectId) -> io::Result<ObjectId> {
    let data = ler_objeto(hash)?;
    let null_pos = data
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| domain_error_to_io(DomainError::InvalidCommit))?;

    let header = String::from_utf8_lossy(&data[..null_pos]);
    let size_str = header
        .strip_prefix("commit ")
        .ok_or_else(|| domain_error_to_io(DomainError::InvalidCommit))?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| domain_error_to_io(DomainError::InvalidCommit))?;
    let body = &data[null_pos + 1..];
    if body.len() != declared {
        return Err(domain_error_to_io(DomainError::InvalidCommit));
    }

    for line in String::from_utf8_lossy(body).lines() {
        if let Some(tree_hash) = line.strip_prefix("tree ") {
            if let Ok(obj_id) = ObjectId::from_hex(tree_hash) {
                return Ok(obj_id);
            }
            return Err(domain_error_to_io(DomainError::InvalidCommit));
        }
    }

    Err(domain_error_to_io(DomainError::InvalidCommit))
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

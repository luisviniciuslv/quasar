use std::{fs, io};
use std::path::{Path, PathBuf};
use sha1::{Digest, Sha1};
use crate::domain::commit::{CommitMeta, build_commit_content};
use crate::domain::hash::ObjectId;
use crate::repo::io::{read_compressed, write_compressed};

const OBJECTS_DIR: &str = ".quasar/objects";

// Esta funcao salva qualquer coisa (Blob, Tree ou Commit) na pasta de objetos
pub fn gravar_objeto(tipo: &str, conteudo: &[u8]) -> io::Result<ObjectId> {
    let header = format!("{} {}\0", tipo, conteudo.len());
    let mut store_data = header.into_bytes();
    store_data.extend_from_slice(conteudo);

    let mut hasher = Sha1::new();
    hasher.update(&store_data);
    let hash_result: [u8; 20] = hasher.finalize().into();
    let obj_id = ObjectId::from_bytes(hash_result);

    let obj_path = object_path_for_type(tipo, &obj_id)?;
    if let Some(parent) = obj_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if !obj_path.exists() {
        write_compressed(&obj_path, &store_data)?;
    }

    Ok(obj_id)
}

// Como funciona: serializa um commit no formato de objeto e grava em objetos.
// Papel no codigo: centraliza o formato de commit em um unico lugar.
pub fn write_commit(commit: &CommitMeta) -> io::Result<ObjectId> {
    let content = build_commit_content(commit);
    gravar_objeto("commit", content.as_bytes())
}

pub fn ler_objeto(obj_id: &ObjectId) -> io::Result<Vec<u8>> {
    let obj_path = find_object_path(obj_id).ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Objeto nao encontrado")
    })?;

    let decompressed = read_compressed(&obj_path)?;

    let mut hasher = Sha1::new();
    hasher.update(&decompressed);
    let calc_result: [u8; 20] = hasher.finalize().into();
    if calc_result != obj_id.0 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Objeto com hash invalido"));
    }

    Ok(decompressed)
}

pub fn object_path_for_type(obj_type: &str, obj_id: &ObjectId) -> io::Result<PathBuf> {
    let base = object_base_dir(obj_type)?;
    let hash_hex = obj_id.to_hex();
    let (dir_name, file_name) = hash_hex.split_at(2);
    Ok(base.join(dir_name).join(file_name))
}

pub fn object_base_dir(obj_type: &str) -> io::Result<PathBuf> {
    let dir = match obj_type {
        "blob" => "blobs",
        "tree" => "trees",
        "commit" => "commits",
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Tipo de objeto invalido",
            ))
        }
    };
    Ok(Path::new(OBJECTS_DIR).join(dir))
}

fn find_object_path(obj_id: &ObjectId) -> Option<PathBuf> {
    let types = ["commit", "tree", "blob"];
    for obj_type in types {
        if let Ok(path) = object_path_for_type(obj_type, obj_id) {
            if path.exists() {
                return Some(path);
            }
        }
    }

    let legacy_path = legacy_object_path(obj_id);
    if legacy_path.exists() {
        return Some(legacy_path);
    }

    None
}

fn legacy_object_path(obj_id: &ObjectId) -> PathBuf {
    let hash_hex = obj_id.to_hex();
    let (dir_name, file_name) = hash_hex.split_at(2);
    Path::new(OBJECTS_DIR).join(dir_name).join(file_name)
}

use std::{fs, io};
use std::path::{Path, PathBuf};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use sha1::{Sha1, Digest};
use std::io::Write;
use flate2::read::ZlibDecoder;
use std::io::Read;

const OBJECTS_DIR: &str = ".quasar/objects";

// Esta função salva qualquer coisa (Blob, Tree ou Commit) na past de objetos
pub fn gravar_objeto(tipo: &str, conteudo: &[u8]) -> io::Result<String> {
    let header = format!("{} {}\0", tipo, conteudo.len());
    let mut store_data = header.into_bytes();
    store_data.extend_from_slice(conteudo);

    let mut hasher = Sha1::new();
    hasher.update(&store_data);
    let hash_result = hasher.finalize();
    let hash_hex = hex::encode(hash_result);

    let obj_path = object_path_for_type(tipo, &hash_hex)?;
    if let Some(parent) = obj_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if !obj_path.exists() {
        let file = fs::File::create(obj_path)?;
        let mut encoder = ZlibEncoder::new(file, Compression::fast());
        encoder.write_all(&store_data)?;
        encoder.finish()?;
    }
    
    Ok(hash_hex) // Retorna o SHA1 de 40 caracteres
}

pub fn ler_objeto(hash_hex: &str) -> io::Result<Vec<u8>> {
    if !is_hash_hex(hash_hex) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Hash invalido"));
    }

    let obj_path = find_object_path(hash_hex).ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Objeto nao encontrado")
    })?;

    let mut compressed = Vec::new();
    fs::File::open(obj_path)?.read_to_end(&mut compressed)?;
    let mut decoder = ZlibDecoder::new(&compressed[..]);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed)?;

    let mut hasher = Sha1::new();
    hasher.update(&decompressed);
    let calc_hex = hex::encode(hasher.finalize());
    if calc_hex != hash_hex {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Objeto com hash invalido"));
    }

    Ok(decompressed)
}

pub fn ler_objeto_hash(hash: &[u8; 20]) -> io::Result<Vec<u8>> {
    let hash_hex = hex::encode(hash);
    ler_objeto(&hash_hex)
}

fn is_hash_hex(value: &str) -> bool {
    value.len() == 40 && value.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn object_path_for_type(obj_type: &str, hash_hex: &str) -> io::Result<PathBuf> {
    if !is_hash_hex(hash_hex) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Hash invalido"));
    }
    let base = object_base_dir(obj_type)?;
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

fn find_object_path(hash_hex: &str) -> Option<PathBuf> {
    let types = ["commit", "tree", "blob"];
    for obj_type in types {
        if let Ok(path) = object_path_for_type(obj_type, hash_hex) {
            if path.exists() {
                return Some(path);
            }
        }
    }

    let legacy_path = legacy_object_path(hash_hex);
    if legacy_path.exists() {
        return Some(legacy_path);
    }

    None
}

fn legacy_object_path(hash_hex: &str) -> PathBuf {
    let (dir_name, file_name) = hash_hex.split_at(2);
    Path::new(OBJECTS_DIR).join(dir_name).join(file_name)
}

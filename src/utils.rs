use std::{fs, io};
use std::path::Path;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use sha1::{Sha1, Digest};
use std::io::Write;

// Esta função salva qualquer coisa (Blob, Tree ou Commit) na past de objetos
pub fn gravar_objeto(tipo: &str, conteudo: &[u8]) -> io::Result<String> {
    let header = format!("{} {}\0", tipo, conteudo.len());
    let mut store_data = header.into_bytes();
    store_data.extend_from_slice(conteudo);

    let mut hasher = Sha1::new();
    hasher.update(&store_data);
    let hash_result = hasher.finalize();
    let hash_hex = hex::encode(hash_result);

    let (dir_name, file_name) = hash_hex.split_at(2);
    let obj_dir = Path::new(".quasar/objects").join(dir_name);
    fs::create_dir_all(&obj_dir)?;

    let obj_path = obj_dir.join(file_name);
    if !obj_path.exists() {
        let file = fs::File::create(obj_path)?;
        let mut encoder = ZlibEncoder::new(file, Compression::fast());
        encoder.write_all(&store_data)?;
        encoder.finish()?;
    }
    
    Ok(hash_hex) // Retorna o SHA1 de 40 caracteres
}

// Como funciona: define o formato do header de blob e sua validacao.
// Papel no codigo: centraliza o parsing/serializacao de blob no dominio.

use std::io;

// Como funciona: cria o header binario "blob <size>\0".
// Papel no codigo: garante consistencia ao escrever blobs.
pub(crate) fn build_blob_header(size: u64) -> String {
    format!("blob {}\0", size)
}

// Como funciona: valida o header e retorna o tamanho declarado.
// Papel no codigo: padroniza a leitura de blobs em diferentes comandos.
pub(crate) fn parse_blob_header(header: &[u8]) -> io::Result<usize> {
    let header = std::str::from_utf8(header)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;
    let size_str = header
        .strip_prefix("blob ")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;
    Ok(declared)
}

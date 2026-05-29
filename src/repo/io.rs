use std::{fs, io};
use std::io::{Read, Write};
use std::path::Path;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

pub(crate) fn write_compressed(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if !path.exists() {
        let file = fs::File::create(path)?;
        let mut encoder = ZlibEncoder::new(file, Compression::fast());
        encoder.write_all(data)?;
        encoder.finish()?;
    }
    Ok(())
}

pub(crate) fn read_compressed(path: &Path) -> io::Result<Vec<u8>> {
    let mut compressed = Vec::new();
    fs::File::open(path)?.read_to_end(&mut compressed)?;
    let mut decoder = ZlibDecoder::new(&compressed[..]);
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed)?;
    Ok(decompressed)
}

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use sha1::{Digest, Sha1};
use crate::domain::index::IndexEntry;
use crate::domain::hash::ObjectId;

// Formato binario do index:
// [magic 4][version u32][count u32] { [path_len u16][mode u32][mtime i64][size u64][hash 20][path bytes] } [checksum 20]
const INDEX_MAGIC: [u8; 4] = *b"QIDX";
const INDEX_VERSION: u32 = 2;

fn index_path() -> PathBuf {
    Path::new(".quasar").join("index")
}

fn normalize_path(path: &Path) -> String {
    let mut normalized = path.to_string_lossy().replace('\\', "/");
    if normalized.starts_with("//?/") {
        normalized = normalized.trim_start_matches("//?/").to_string();
    }
    normalized.trim_start_matches("./").to_string()
}

fn file_mtime_secs(metadata: &fs::Metadata) -> io::Result<u64> {
    let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let duration = modified
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Ok(duration.as_secs())
}

pub fn index_entry_from_path(
    repo_root: &Path,
    path: &Path,
    hash: ObjectId,
) -> io::Result<IndexEntry> {
    let metadata = fs::metadata(path)?;
    let mode = if metadata.permissions().readonly() { 0o100444 } else { 0o100644 };
    let mtime_secs = file_mtime_secs(&metadata)?;
    let size = metadata.len();
    let rel = match path.strip_prefix(repo_root) {
        Ok(p) => normalize_path(p),
        Err(_) => normalize_path(path),
    };

    Ok(IndexEntry {
        path: rel,
        mode,
        mtime_secs,
        size,
        hash,
    })
}

pub fn read_index() -> io::Result<Vec<IndexEntry>> {
    let path = index_path();
    if !path.exists() {
        return Ok(Vec::new());
    }

    let mut file = fs::File::open(path)?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;

    let mut cursor = 0usize;
    let mut take = |n: usize| -> io::Result<&[u8]> {
        if cursor + n > data.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Index truncado"));
        }
        let slice = &data[cursor..cursor + n];
        cursor += n;
        Ok(slice)
    };

    let magic = take(4)?;
    if magic != INDEX_MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Index com magic invalido"));
    }

    let version = u32::from_le_bytes(take(4)?.try_into().unwrap());
    if version != 1 && version != INDEX_VERSION {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Index com versao invalida"));
    }

    let count = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
    let mut entries = Vec::with_capacity(count);

    for _ in 0..count {
        let path_len = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
        let mode = u32::from_le_bytes(take(4)?.try_into().unwrap());
        let mtime_secs = u64::from_le_bytes(take(8)?.try_into().unwrap());
        let size = u64::from_le_bytes(take(8)?.try_into().unwrap());
        let hash_bytes: [u8; 20] = take(20)?.try_into().unwrap();
        let hash = ObjectId::from_bytes(hash_bytes);
        let path_bytes = take(path_len)?;
        let path = String::from_utf8(path_bytes.to_vec())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Caminho invalido"))?;

        entries.push(IndexEntry {
            path,
            mode,
            mtime_secs,
            size,
            hash,
        });
    }

    if version == 1 {
        if cursor != data.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Index com tamanho invalido"));
        }
    } else {
        if cursor + 20 != data.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Index com tamanho invalido"));
        }
        let stored = &data[cursor..cursor + 20];
        let mut hasher = Sha1::new();
        hasher.update(&data[..cursor]);
        let calc = hasher.finalize();
        if stored != calc.as_slice() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Index com checksum invalido",
            ));
        }
    }

    validate_entries(&entries)?;

    Ok(entries)
}

pub fn write_index(entries: &[IndexEntry]) -> io::Result<()> {
    validate_entries(entries)?;
    let mut data = Vec::with_capacity(12 + entries.len() * 64);

    data.extend_from_slice(&INDEX_MAGIC);
    data.extend_from_slice(&INDEX_VERSION.to_le_bytes());
    data.extend_from_slice(&(entries.len() as u32).to_le_bytes());

    for entry in entries {
        let path_bytes = entry.path.as_bytes();
        let path_len = u16::try_from(path_bytes.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "Caminho muito longo"))?;

        data.extend_from_slice(&path_len.to_le_bytes());
        data.extend_from_slice(&entry.mode.to_le_bytes());
        data.extend_from_slice(&entry.mtime_secs.to_le_bytes());
        data.extend_from_slice(&entry.size.to_le_bytes());
        data.extend_from_slice(entry.hash.as_bytes());
        data.extend_from_slice(path_bytes);
    }

    if INDEX_VERSION >= 2 {
        let mut hasher = Sha1::new();
        hasher.update(&data);
        let checksum = hasher.finalize();
        data.extend_from_slice(checksum.as_slice());
    }

    fs::write(index_path(), data)
}

fn validate_entries(entries: &[IndexEntry]) -> io::Result<()> {
    let mut seen = HashSet::new();
    for entry in entries {
        if entry.path.contains('\\') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Caminho invalido no index",
            ));
        }
        if !seen.insert(&entry.path) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Index com caminhos duplicados",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use std::{fs, io};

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
        let repo_path = base.join(format!("quasar-test-{}", nanos));
        fs::create_dir_all(&repo_path)?;

        let original = std::env::current_dir()?;
        std::env::set_current_dir(&repo_path)?;
        fs::create_dir_all(Path::new(".quasar/objects/trees"))?;
        fs::create_dir_all(Path::new(".quasar/refs/heads"))?;
        fs::write(Path::new(".quasar/HEAD"), "ref: refs/heads/main\n")?;

        let result = f(&repo_path);

        std::env::set_current_dir(original)?;
        let _ = fs::remove_dir_all(&repo_path);

        result
    }

    #[test]
    fn index_roundtrip_preserves_entries() -> io::Result<()> {
        with_temp_repo(|_| {
            let entries = vec![
                IndexEntry {
                    path: "src/main.rs".to_string(),
                    mode: 0o100644,
                    mtime_secs: 10,
                    size: 120,
                    hash: ObjectId::from_bytes([1u8; 20]),
                },
                IndexEntry {
                    path: "README.md".to_string(),
                    mode: 0o100644,
                    mtime_secs: 20,
                    size: 33,
                    hash: ObjectId::from_bytes([2u8; 20]),
                },
            ];

            write_index(&entries)?;
            let read_back = read_index()?;
            assert_eq!(entries, read_back);
            Ok(())
        })
    }

    #[test]
    fn index_checksum_detects_corruption() -> io::Result<()> {
        with_temp_repo(|_| {
            let entries = vec![IndexEntry {
                path: "file.txt".to_string(),
                mode: 0o100644,
                mtime_secs: 10,
                size: 4,
                hash: ObjectId::from_bytes([9u8; 20]),
            }];

            write_index(&entries)?;
            let path = super::index_path();
            let mut data = fs::read(&path)?;
            if let Some(last) = data.last_mut() {
                *last ^= 0xFF;
            }
            fs::write(&path, data)?;

            let err = read_index().unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            Ok(())
        })
    }
}

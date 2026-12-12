// Como funciona: implementa o fluxo do `add` e organiza a coleta/serializacao de blobs.
// Papel no codigo: concentra a logica de indexacao para manter `commands` como camada fina.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use flate2::write::ZlibEncoder;
use flate2::Compression;
use sha1::{Digest, Sha1};
use memmap2::Mmap;
use rayon::prelude::*;
use crate::repository::{index_entry_from_path, read_index, write_index};
use crate::repo::objects::{object_base_dir, object_path_for_type};
use crate::domain::blob::build_blob_header;
use crate::domain::hash::ObjectId;
use crate::services::ignore_service::IgnoreMatcher;

const LARGE_FILE_THRESHOLD: u64 = 8 * 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

// Como funciona: valida args, resolve paths, gera blobs e atualiza o index.
// Papel no codigo: ponto unico para a logica do comando `add`.
pub(crate) fn run_add(args: Vec<String>) -> io::Result<()> {
    if args.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Especifique um arquivo para o add"));
    }

    let mut update = false;
    let mut targets = Vec::new();
    for arg in &args {
        if arg == "-u" {
            update = true;
        } else {
            targets.push(arg.clone());
        }
    }

    let repo_root = std::env::current_dir()?.canonicalize()?;
    let ignore = IgnoreMatcher::new(&repo_root)?;
    let mut entries = read_index()?;

    normalize_entries(&mut entries, &repo_root);

    if update && targets.is_empty() {
        targets = entries.iter().map(|e| e.path.clone()).collect();
    }

    let mut add_paths = Vec::new();
    let mut remove_targets = Vec::new();

    for target in &targets {
        let path = Path::new(target);
        if !is_safe_target(&repo_root, path)? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Caminho fora do repositorio",
            ));
        }
        if path.exists() {
            collect_paths(&repo_root, path, &ignore, &mut add_paths)?;
        } else if update {
            remove_targets.push(to_relative_path(&repo_root, path));
        } else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "O sistema nao pode encontrar o arquivo especificado",
            ));
        }
    }

    if add_paths.is_empty() && remove_targets.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Nenhum arquivo encontrado"));
    }

    let mut map: BTreeMap<String, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.path.clone(), i))
        .collect();

    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let mut small_paths = Vec::new();
    let mut large_paths = Vec::new();
    for path in add_paths {
        let metadata = fs::metadata(&path)?;
        let size = metadata.len();
        let rel = to_relative_path(&repo_root, &path);

        if let Some(&idx) = map.get(&rel) {
            if is_stat_clean(&entries[idx], &metadata, now_secs)? {
                continue;
            }
        }

        if size >= LARGE_FILE_THRESHOLD {
            large_paths.push(path);
        } else {
            small_paths.push(path);
        }
    }

    let mut results = Vec::new();
    if !small_paths.is_empty() {
        let small_results: io::Result<Vec<(PathBuf, ObjectId)>> = small_paths
            .par_iter()
            .map(|path| hash_path(path))
            .collect();
        results.extend(small_results?);
    }

    for path in &large_paths {
        results.push(hash_path(path)?);
    }

    let mut added_count = 0usize;
    for (path_buf, obj_id) in results {
        let entry = index_entry_from_path(&repo_root, &path_buf, obj_id)?;
        if let Some(idx) = map.get(&entry.path).copied() {
            let changed = entries[idx].hash != entry.hash || entries[idx].mode != entry.mode;
            entries[idx] = entry;
            if changed {
                added_count += 1;
            }
        } else {
            map.insert(entry.path.clone(), entries.len());
            entries.push(entry);
            added_count += 1;
        }
    }

    let removed_count = remove_index_entries(&mut entries, &remove_targets);

    write_index(&entries)?;

    println!(
        "{} arquivo(s) adicionados, {} removido(s) do index",
        added_count,
        removed_count
    );

    Ok(())
}

fn is_stat_clean(
    existing: &crate::repository::IndexEntry,
    metadata: &fs::Metadata,
    now_secs: u64,
) -> io::Result<bool> {
    let mode = if metadata.permissions().readonly() { 0o100444 } else { 0o100644 };
    let size = metadata.len();
    let mtime_secs = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    // Evita "racy git": so confia no stat sem re-hashear se o mtime tiver mais de 1s de margem.
    if existing.mode != mode
        || existing.size != size
        || existing.mtime_secs != mtime_secs
        || mtime_secs + 1 >= now_secs
    {
        return Ok(false);
    }

    let blob_path = object_path_for_type("blob", &existing.hash)?;
    Ok(blob_path.exists())
}

fn collect_paths(
    repo_root: &Path,
    path: &Path,
    ignore: &IgnoreMatcher,
    output: &mut Vec<PathBuf>,
) -> io::Result<()> {
    if path.is_dir() {
        if ignore.is_ignored(repo_root, path, true) {
            return Ok(());
        }
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            collect_paths(repo_root, &entry.path(), ignore, output)?;
        }
    } else if path.is_file() {
        if !ignore.is_ignored(repo_root, path, false) {
            output.push(path.to_path_buf());
        }
    }

    Ok(())
}

fn normalize_path(path: &Path) -> String {
    let mut normalized = path.to_string_lossy().replace('\\', "/");
    if normalized.starts_with("//?/") {
        normalized = normalized.trim_start_matches("//?/").to_string();
    }
    normalized.trim_start_matches("./").to_string()
}

fn normalize_entries(entries: &mut [crate::repository::IndexEntry], repo_root: &Path) {
    for entry in entries {
        let path = Path::new(&entry.path);
        entry.path = to_relative_path(repo_root, path);
    }
}

fn to_relative_path(repo_root: &Path, path: &Path) -> String {
    if path.is_absolute() || is_windows_abs(path) {
        match path.strip_prefix(repo_root) {
            Ok(p) => normalize_path(p),
            Err(_) => {
                let path_norm = normalize_path(path);
                let repo_norm = normalize_path(repo_root);
                if starts_with_path(&path_norm, &repo_norm) {
                    path_norm[repo_norm.len()..]
                        .trim_start_matches('/')
                        .to_string()
                } else {
                    path_norm
                }
            }
        }
    } else {
        normalize_path(path)
    }
}

fn starts_with_path(path: &str, prefix: &str) -> bool {
    if cfg!(windows) {
        path.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase())
    } else {
        path.starts_with(prefix)
    }
}

fn is_windows_abs(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() < 3 {
        return false;
    }
    let drive = bytes[0];
    bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
        && (drive as char).is_ascii_alphabetic()
}

fn is_safe_target(repo_root: &Path, target: &Path) -> io::Result<bool> {
    if target.components().any(|component| {
        matches!(component, std::path::Component::ParentDir)
    }) {
        return Ok(false);
    }

    if target.is_absolute() {
        if !target.exists() {
            return Ok(false);
        }
        let canon = target.canonicalize()?;
        return Ok(canon.starts_with(repo_root));
    }

    let joined = repo_root.join(target);
    if joined.exists() {
        let canon = joined.canonicalize()?;
        return Ok(canon.starts_with(repo_root));
    }

    Ok(true)
}

fn remove_index_entries(entries: &mut Vec<crate::repository::IndexEntry>, targets: &[String]) -> usize {
    if targets.is_empty() {
        return 0;
    }

    let mut removed = 0usize;
    let mut i = 0usize;
    while i < entries.len() {
        let path = &entries[i].path;
        if targets.iter().any(|t| is_same_or_child(path, t)) {
            entries.swap_remove(i);
            removed += 1;
        } else {
            i += 1;
        }
    }

    removed
}

fn is_same_or_child(path: &str, target: &str) -> bool {
    if path == target {
        return true;
    }
    let mut target = target.to_string();
    if target.ends_with('/') {
        target.pop();
    }
    path.starts_with(&(target + "/"))
}

fn write_blob_object(path: &Path) -> io::Result<ObjectId> {
    let metadata = fs::metadata(path)?;
    let size = metadata.len();
    let header = build_blob_header(size);

    let tmp_path = temp_object_path()?;
    if let Some(parent) = tmp_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file = fs::File::create(&tmp_path)?;
    let mut encoder = ZlibEncoder::new(file, Compression::fast());

    let mut hasher = Sha1::new();
    hasher.update(header.as_bytes());
    encoder.write_all(header.as_bytes())?;

    if size >= LARGE_FILE_THRESHOLD {
        let file = fs::File::open(path)?;
        let mmap = unsafe { Mmap::map(&file)? };
        hasher.update(&mmap);
        encoder.write_all(&mmap)?;
    } else {
        let file = fs::File::open(path)?;
        let mut reader = BufReader::new(file);
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            encoder.write_all(&buffer[..read])?;
        }
    }

    encoder.finish()?;

    let hash_result: [u8; 20] = hasher.finalize().into();
    let obj_id = ObjectId::from_bytes(hash_result);
    let blob_path = object_path_for_type("blob", &obj_id)?;

    if blob_path.exists() {
        let _ = fs::remove_file(&tmp_path);
        return Ok(obj_id);
    }

    if let Some(parent) = blob_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if let Err(err) = fs::rename(&tmp_path, &blob_path) {
        if blob_path.exists() {
            let _ = fs::remove_file(&tmp_path);
        } else {
            return Err(err);
        }
    }

    Ok(obj_id)
}

fn hash_path(path: &Path) -> io::Result<(PathBuf, ObjectId)> {
    let obj_id = write_blob_object(path)?;
    Ok((path.to_path_buf(), obj_id))
}

fn temp_object_path() -> io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    Ok(object_base_dir("blob")?
        .join("tmp")
        .join(format!("tmp-{}-{}", nanos, counter)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use std::{fs, io};
    use crate::commands::bigbang::bigbang;
    use crate::repository::{read_index, write_index, IndexEntry};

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
        let repo_path = base.join(format!("quasar-add-test-{}", nanos));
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
    fn add_single_file_updates_index() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("a.txt", b"hello")?;
            run_add(vec!["a.txt".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            assert!(entries[0].path.ends_with("a.txt"));
            Ok(())
        })
    }

    #[test]
    fn add_directory_is_recursive_and_skips_quasar() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::create_dir_all("src")?;
            fs::write("src/one.txt", b"1")?;
            fs::write("src/two.txt", b"2")?;
            fs::create_dir_all(".quasar/objects/blobs")?;
            fs::write(".quasar/ignored.txt", b"x")?;

            run_add(vec!["src".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 2);
            assert!(entries.iter().all(|e| !e.path.contains(".quasar")));
            Ok(())
        })
    }

    #[test]
    fn add_large_file_uses_mmap_path() -> io::Result<()> {
        with_temp_repo(|_| {
            let size = LARGE_FILE_THRESHOLD + 1024;
            let data = vec![b'a'; size as usize];
            fs::write("big.bin", &data)?;

            run_add(vec!["big.bin".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);

            let obj_path = object_path_for_type("blob", &entries[0].hash)?;
            assert!(obj_path.exists());
            Ok(())
        })
    }

    #[test]
    fn add_update_removes_deleted_files() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("gone.txt", b"bye")?;
            run_add(vec!["gone.txt".to_string()])?;

            fs::remove_file("gone.txt")?;
            run_add(vec!["-u".to_string(), "gone.txt".to_string()])?;

            let entries = read_index()?;
            assert!(entries.is_empty());
            Ok(())
        })
    }

    #[test]
    fn add_update_without_targets_uses_index() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("keep.txt", b"ok")?;
            fs::write("remove.txt", b"no")?;
            run_add(vec!["keep.txt".to_string()])?;
            run_add(vec!["remove.txt".to_string()])?;

            fs::remove_file("remove.txt")?;
            run_add(vec!["-u".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            assert!(entries[0].path.ends_with("keep.txt"));
            Ok(())
        })
    }

    #[test]
    fn add_respects_quasarignore() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write(".quasarignore", "*.log\n/skip.txt\n")?;
            fs::write("keep.txt", b"ok")?;
            fs::write("skip.txt", b"no")?;
            fs::write("debug.log", b"no")?;

            run_add(vec![".".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            assert!(entries[0].path.ends_with("keep.txt"));
            Ok(())
        })
    }

    #[test]
    fn add_stores_relative_paths() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::create_dir_all("dir")?;
            fs::write("dir/file.txt", b"data")?;

            run_add(vec![".".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].path, "dir/file.txt");
            assert!(!entries[0].path.contains('\\'));
            Ok(())
        })
    }

    #[test]
    fn add_normalizes_absolute_paths_in_index() -> io::Result<()> {
        with_temp_repo(|repo_root| {
            fs::write("keep.txt", b"ok")?;

            let obj_id = write_blob_object(Path::new("keep.txt"))?;

            let abs = repo_root.join("keep.txt");
            let abs_norm = abs.to_string_lossy().replace('\\', "/");
            let entry = IndexEntry {
                path: abs_norm,
                mode: 0o100644,
                mtime_secs: 0,
                size: 0,
                hash: obj_id,
            };
            write_index(&[entry])?;

            run_add(vec!["-u".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].path, "keep.txt");
            Ok(())
        })
    }
}

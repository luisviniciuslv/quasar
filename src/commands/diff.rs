use std::collections::HashSet;
use std::{fs, io};
use std::path::Path;
use crate::commands::add::IgnoreMatcher;
use crate::repository::read_index;
use crate::utils::ler_objeto_hash;

pub fn diff(_args: Vec<String>) -> io::Result<()> {
    let entries = read_index()?;
    let mut any = false;
    for entry in &entries {
        let path = Path::new(&entry.path);
        let blob = read_blob_content(&entry.hash)?;

        if !path.exists() {
            any = true;
            print_deleted(&entry.path, &blob);
            continue;
        }

        let working = fs::read(path)?;
        if working == blob {
            continue;
        }

        any = true;
        if is_binary(&blob) || is_binary(&working) {
            println!("diff -- {}", entry.path);
            println!("Binary files differ: {}", entry.path);
            continue;
        }

        print_text_diff(&entry.path, &blob, &working);
    }

    let untracked = list_untracked_files()?;
    if !untracked.is_empty() {
        any = true;
        for path in untracked {
            println!("new file: {}", path);
        }
    }

    if !any {
        if entries.is_empty() {
            println!("Index vazio");
        } else {
            println!("Sem diferencas");
        }
    }

    Ok(())
}

fn list_untracked_files() -> io::Result<Vec<String>> {
    let repo_root = std::env::current_dir()?.canonicalize()?;
    let ignore = IgnoreMatcher::new(&repo_root)?;
    let entries = read_index()?;
    let tracked: HashSet<String> = entries.into_iter().map(|e| e.path).collect();

    let mut out = Vec::new();
    collect_untracked(&repo_root, &repo_root, &ignore, &tracked, &mut out)?;
    out.sort();
    Ok(out)
}

fn collect_untracked(
    repo_root: &Path,
    dir: &Path,
    ignore: &IgnoreMatcher,
    tracked: &HashSet<String>,
    out: &mut Vec<String>,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = entry.metadata()?;

        if metadata.is_dir() {
            if ignore.is_ignored(repo_root, &path, true) {
                continue;
            }
            collect_untracked(repo_root, &path, ignore, tracked, out)?;
            continue;
        }

        if !metadata.is_file() {
            continue;
        }

        if ignore.is_ignored(repo_root, &path, false) {
            continue;
        }

        let rel = path.strip_prefix(repo_root).unwrap_or(&path);
        let rel = normalize_path(rel);
        if !tracked.contains(&rel) {
            out.push(rel);
        }
    }

    Ok(())
}

fn normalize_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn read_blob_content(hash: &[u8; 20]) -> io::Result<Vec<u8>> {
    let decompressed = ler_objeto_hash(hash)?;

    let null_pos = decompressed
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;

    let header = String::from_utf8_lossy(&decompressed[..null_pos]);
    let size_str = header
        .strip_prefix("blob ")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"))?;
    let body = decompressed[null_pos + 1..].to_vec();
    if body.len() != declared {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Blob invalido"));
    }

    Ok(body)
}

fn is_binary(data: &[u8]) -> bool {
    data.iter().any(|b| *b == 0)
}

fn print_deleted(path: &str, blob: &[u8]) {
    println!("diff -- {}", path);
    println!("--- {}", path);
    println!("+++ /dev/null");
    for line in to_lines(blob) {
        println!("-{}", line);
    }
}

fn print_text_diff(path: &str, old: &[u8], new: &[u8]) {
    println!("diff -- {}", path);
    println!("--- {}", path);
    println!("+++ {}", path);

    let old_lines = to_lines(old);
    let new_lines = to_lines(new);
    for line in diff_lines(&old_lines, &new_lines) {
        println!("{}", line);
    }
}

fn to_lines(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    text.lines()
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect()
}

fn diff_lines(old: &[String], new: &[String]) -> Vec<String> {
    let m = old.len();
    let n = new.len();
    let mut lcs = vec![vec![0usize; n + 1]; m + 1];

    for i in (0..m).rev() {
        for j in (0..n).rev() {
            if old[i] == new[j] {
                lcs[i][j] = lcs[i + 1][j + 1] + 1;
            } else {
                lcs[i][j] = lcs[i + 1][j].max(lcs[i][j + 1]);
            }
        }
    }

    let mut out = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < m && j < n {
        if old[i] == new[j] {
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            out.push(format!("-{}", old[i]));
            i += 1;
        } else {
            out.push(format!("+{}", new[j]));
            j += 1;
        }
    }

    while i < m {
        out.push(format!("-{}", old[i]));
        i += 1;
    }
    while j < n {
        out.push(format!("+{}", new[j]));
        j += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use std::{fs, io};
    use crate::commands::add::add;
    use crate::commands::bigbang::bigbang;
    use crate::repository::read_index;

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
        let repo_path = base.join(format!("quasar-diff-test-{}", nanos));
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
    fn diff_lines_detects_insert_delete() {
        let old = vec!["a".to_string(), "b".to_string()];
        let new = vec!["a".to_string(), "c".to_string()];
        let out = diff_lines(&old, &new);
        assert!(out.contains(&"-b".to_string()));
        assert!(out.contains(&"+c".to_string()));
    }

    #[test]
    fn read_blob_content_matches_working() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("file.txt", b"linha1\nlinha2\n")?;
            add(vec!["file.txt".to_string()])?;

            let entries = read_index()?;
            assert_eq!(entries.len(), 1);
            let blob = read_blob_content(&entries[0].hash)?;
            assert_eq!(blob, b"linha1\nlinha2\n");
            Ok(())
        })
    }

    #[test]
    fn diff_reports_binary_files() -> io::Result<()> {
        with_temp_repo(|_| {
            let data = vec![0u8, 1u8, 2u8];
            fs::write("bin.dat", &data)?;
            add(vec!["bin.dat".to_string()])?;
            fs::write("bin.dat", &[0u8, 9u8, 9u8])?;

            let entries = read_index()?;
            let blob = read_blob_content(&entries[0].hash)?;
            assert!(is_binary(&blob));
            assert!(is_binary(&fs::read("bin.dat")?));
            Ok(())
        })
    }

    #[test]
    fn diff_deleted_file_has_blob_content() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("gone.txt", b"line1\nline2\n")?;
            add(vec!["gone.txt".to_string()])?;
            fs::remove_file("gone.txt")?;

            let entries = read_index()?;
            let blob = read_blob_content(&entries[0].hash)?;
            let lines = to_lines(&blob);
            assert_eq!(lines, vec!["line1".to_string(), "line2".to_string()]);
            Ok(())
        })
    }

    #[test]
    fn list_untracked_files_reports_new_files() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("novo.txt", b"conteudo")?;

            let untracked = list_untracked_files()?;
            assert!(untracked.contains(&"novo.txt".to_string()));
            Ok(())
        })
    }

    #[test]
    fn list_untracked_files_skips_tracked_and_ignored() -> io::Result<()> {
        with_temp_repo(|_| {
            fs::write("track.txt", b"ok")?;
            add(vec!["track.txt".to_string()])?;

            fs::write(".quasarignore", "*.log\n")?;
            fs::write("debug.log", b"ignore")?;
            fs::write("novo.txt", b"exibe")?;

            let untracked = list_untracked_files()?;
            assert!(untracked.contains(&"novo.txt".to_string()));
            assert!(!untracked.contains(&"track.txt".to_string()));
            assert!(!untracked.contains(&"debug.log".to_string()));
            Ok(())
        })
    }
}

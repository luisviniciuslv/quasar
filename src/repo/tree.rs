use std::io;
use crate::domain::index::{IndexEntry, TreeNode, insert_entry};
use crate::domain::hash::ObjectId;
use crate::repo::objects::gravar_objeto;

fn write_tree(node: &TreeNode) -> io::Result<ObjectId> {
    let mut content = Vec::new();
    let mut names: Vec<String> = node
        .files
        .keys()
        .cloned()
        .chain(node.dirs.keys().cloned())
        .collect();
    names.sort();

    for name in names {
        if let Some(file) = node.files.get(&name) {
            let mode_str = format!("{:o}", file.mode);
            content.extend_from_slice(format!("{} {}\0", mode_str, name).as_bytes());
            content.extend_from_slice(file.hash.as_bytes());
        } else if let Some(dir) = node.dirs.get(&name) {
            let dir_obj_id = write_tree(dir)?;
            content.extend_from_slice(b"40000 ");
            content.extend_from_slice(name.as_bytes());
            content.extend_from_slice(b"\0");
            content.extend_from_slice(dir_obj_id.as_bytes());
        }
    }

    gravar_objeto("tree", &content)
}

pub fn write_tree_from_index(entries: &[IndexEntry]) -> io::Result<ObjectId> {
    let mut root = TreeNode::default();
    for entry in entries {
        insert_entry(&mut root, entry);
    }

    write_tree(&root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use std::{fs, io};
    use flate2::read::ZlibDecoder;
    use std::io::Read;
    use std::path::Path;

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

    fn read_object_decompressed(path: &Path) -> io::Result<Vec<u8>> {
        let mut compressed = Vec::new();
        fs::File::open(path)?.read_to_end(&mut compressed)?;
        let mut decoder = ZlibDecoder::new(&compressed[..]);
        let mut decompressed = Vec::new();
        decoder.read_to_end(&mut decompressed)?;
        Ok(decompressed)
    }


    #[test]
    fn tree_from_index_creates_objects() -> io::Result<()> {
        with_temp_repo(|_| {
            let entries = vec![
                IndexEntry {
                    path: "a.txt".to_string(),
                    mode: 0o100644,
                    mtime_secs: 1,
                    size: 1,
                    hash: ObjectId::from_bytes([3u8; 20]),
                },
                IndexEntry {
                    path: "dir/b.txt".to_string(),
                    mode: 0o100644,
                    mtime_secs: 2,
                    size: 2,
                    hash: ObjectId::from_bytes([4u8; 20]),
                },
            ];

            let root_obj_id = write_tree_from_index(&entries)?;
            let obj_path = crate::repo::objects::object_path_for_type("tree", &root_obj_id)?;
            assert!(obj_path.exists());

            let decompressed = read_object_decompressed(&obj_path)?;
            let body = &decompressed[decompressed.iter().position(|b| *b == 0).unwrap_or(0) + 1..];
            let entries = crate::domain::tree::parse_tree_entries(body)
                .map_err(crate::services::error_map::domain_error_to_io)?;
            assert!(entries.iter().any(|entry| entry.mode == 0o100644 && entry.name == "a.txt"));
            assert!(entries.iter().any(|entry| entry.mode == 0o40000 && entry.name == "dir"));

            let dir_hash = entries
                .iter()
                .find(|entry| entry.mode == 0o40000 && entry.name == "dir")
                .map(|entry| entry.hash.clone())
                .unwrap();
            
            let dir_obj_path = crate::repo::objects::object_path_for_type("tree", &dir_hash)?;
            assert!(dir_obj_path.exists());

            let dir_decompressed = read_object_decompressed(&dir_obj_path)?;
            let dir_body = &dir_decompressed[dir_decompressed.iter().position(|b| *b == 0).unwrap_or(0) + 1..];
            let dir_entries = crate::domain::tree::parse_tree_entries(dir_body)
                .map_err(crate::services::error_map::domain_error_to_io)?;
            assert!(dir_entries.iter().any(|entry| entry.mode == 0o100644 && entry.name == "b.txt"));
            assert!(dir_entries.iter().any(|entry| entry.hash == ObjectId::from_bytes([4u8; 20])));

            Ok(())
        })
    }
}

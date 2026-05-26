use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use crate::utils::gravar_objeto;

// Formato binario do index:
// [magic 4][version u32][count u32] { [path_len u16][mode u32][mtime i64][size u64][hash 20][path bytes] }
const INDEX_MAGIC: [u8; 4] = *b"QIDX";
const INDEX_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexEntry {
	pub path: String,
	pub mode: u32,
	pub mtime_secs: i64,
	pub size: u64,
	pub hash: [u8; 20],
}

#[derive(Default)]
struct TreeNode {
	files: BTreeMap<String, FileEntry>,
	dirs: BTreeMap<String, TreeNode>,
}

#[derive(Clone)]
struct FileEntry {
	mode: u32,
	hash: [u8; 20],
}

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

fn file_mtime_secs(metadata: &fs::Metadata) -> io::Result<i64> {
	let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
	let duration = modified
		.duration_since(UNIX_EPOCH)
		.unwrap_or_default();
	Ok(duration.as_secs() as i64)
}

pub fn index_entry_from_path(
	repo_root: &Path,
	path: &Path,
	hash: [u8; 20],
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
	if version != INDEX_VERSION {
		return Err(io::Error::new(io::ErrorKind::InvalidData, "Index com versao invalida"));
	}

	let count = u32::from_le_bytes(take(4)?.try_into().unwrap()) as usize;
	let mut entries = Vec::with_capacity(count);

	for _ in 0..count {
		let path_len = u16::from_le_bytes(take(2)?.try_into().unwrap()) as usize;
		let mode = u32::from_le_bytes(take(4)?.try_into().unwrap());
		let mtime_secs = i64::from_le_bytes(take(8)?.try_into().unwrap());
		let size = u64::from_le_bytes(take(8)?.try_into().unwrap());
		let hash: [u8; 20] = take(20)?.try_into().unwrap();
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
		data.extend_from_slice(&entry.hash);
		data.extend_from_slice(path_bytes);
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

fn insert_entry(root: &mut TreeNode, entry: &IndexEntry) {
	let mut node = root;
	let mut parts = entry.path.split('/').peekable();

	while let Some(part) = parts.next() {
		if parts.peek().is_none() {
			node.files.insert(
				part.to_string(),
				FileEntry {
					mode: entry.mode,
					hash: entry.hash,
				},
			);
		} else {
			node = node.dirs.entry(part.to_string()).or_default();
		}
	}
}

fn write_tree(node: &TreeNode) -> io::Result<([u8; 20], String)> {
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
			content.extend_from_slice(&file.hash);
		} else if let Some(dir) = node.dirs.get(&name) {
			let (dir_hash_bytes, _dir_hash_hex) = write_tree(dir)?;
			content.extend_from_slice(b"40000 ");
			content.extend_from_slice(name.as_bytes());
			content.extend_from_slice(b"\0");
			content.extend_from_slice(&dir_hash_bytes);
		}
	}

	let tree_hash_hex = gravar_objeto("tree", &content)?;
	let tree_hash_bytes: [u8; 20] = hex::decode(&tree_hash_hex)
		.map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Hash invalido"))?
		.try_into()
		.map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Hash invalido"))?;

	Ok((tree_hash_bytes, tree_hash_hex))
}

pub fn write_tree_from_index(entries: &[IndexEntry]) -> io::Result<String> {
	let mut root = TreeNode::default();
	for entry in entries {
		insert_entry(&mut root, entry);
	}

	let (_hash_bytes, hash_hex) = write_tree(&root)?;
	Ok(hash_hex)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::time::{SystemTime, UNIX_EPOCH};
	use std::{fs, io};
	use flate2::read::ZlibDecoder;
	use std::io::Read;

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
		fs::create_dir_all(Path::new(".quasar/objects"))?;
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

	fn parse_tree_entries(data: &[u8]) -> Vec<(String, String, [u8; 20])> {
		let mut entries = Vec::new();
		let header_end = data.iter().position(|b| *b == 0).unwrap_or(0) + 1;
		let mut i = header_end;

		while i < data.len() {
			let mode_end = data[i..].iter().position(|b| *b == b' ').unwrap();
			let mode = String::from_utf8_lossy(&data[i..i + mode_end]).to_string();
			i += mode_end + 1;

			let name_end = data[i..].iter().position(|b| *b == 0).unwrap();
			let name = String::from_utf8_lossy(&data[i..i + name_end]).to_string();
			i += name_end + 1;

			let hash: [u8; 20] = data[i..i + 20].try_into().unwrap();
			i += 20;

			entries.push((mode, name, hash));
		}

		entries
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
					hash: [1u8; 20],
				},
				IndexEntry {
					path: "README.md".to_string(),
					mode: 0o100644,
					mtime_secs: 20,
					size: 33,
					hash: [2u8; 20],
				},
			];

			write_index(&entries)?;
			let read_back = read_index()?;
			assert_eq!(entries, read_back);
			Ok(())
		})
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
					hash: [3u8; 20],
				},
				IndexEntry {
					path: "dir/b.txt".to_string(),
					mode: 0o100644,
					mtime_secs: 2,
					size: 2,
					hash: [4u8; 20],
				},
			];

			let root_hash = write_tree_from_index(&entries)?;
			assert_eq!(root_hash.len(), 40);

			let (dir_name, file_name) = root_hash.split_at(2);
			let obj_path = Path::new(".quasar/objects").join(dir_name).join(file_name);
			assert!(obj_path.exists());

			let decompressed = read_object_decompressed(&obj_path)?;
			let entries = parse_tree_entries(&decompressed);
			assert!(entries.iter().any(|(mode, name, _)| mode == "100644" && name == "a.txt"));
			assert!(entries.iter().any(|(mode, name, _)| mode == "40000" && name == "dir"));

			let dir_hash = entries
				.iter()
				.find(|(mode, name, _)| mode == "40000" && name == "dir")
				.map(|(_, _, hash)| *hash)
				.unwrap();
			let dir_hash_hex = hex::encode(dir_hash);
			let (dir_name, file_name) = dir_hash_hex.split_at(2);
			let dir_obj_path = Path::new(".quasar/objects").join(dir_name).join(file_name);
			assert!(dir_obj_path.exists());

			let dir_decompressed = read_object_decompressed(&dir_obj_path)?;
			let dir_entries = parse_tree_entries(&dir_decompressed);
			assert!(dir_entries.iter().any(|(mode, name, _)| mode == "100644" && name == "b.txt"));
			assert!(dir_entries.iter().any(|(_, _, hash)| *hash == [4u8; 20]));

			Ok(())
		})
	}
}

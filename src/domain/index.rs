use std::collections::BTreeMap;
use crate::domain::hash::ObjectId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub path: String,
    pub mode: u32,
    pub mtime_secs: u64,
    pub size: u64,
    pub hash: ObjectId,
}

#[derive(Default)]
pub(crate) struct TreeNode {
    pub(crate) files: BTreeMap<String, FileEntry>,
    pub(crate) dirs: BTreeMap<String, TreeNode>,
}

#[derive(Clone)]
pub(crate) struct FileEntry {
    pub(crate) mode: u32,
    pub(crate) hash: ObjectId,
}

pub(crate) fn insert_entry(root: &mut TreeNode, entry: &IndexEntry) {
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

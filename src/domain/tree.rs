// Como funciona: representa entradas de tree e valida o parsing do formato binario.
// Papel no codigo: centraliza o formato de tree fora da camada de comandos.

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::hash::ObjectId;

#[derive(Debug)]
pub(crate) struct TreeEntry {
    pub(crate) mode: u32,
    pub(crate) name: String,
    pub(crate) hash: ObjectId,
    pub(crate) is_tree: bool,
}

// Como funciona: interpreta o payload de tree (sem header) e devolve entradas tipadas.
// Papel no codigo: garante parsing consistente para comandos e testes.
pub(crate) fn parse_tree_entries(body: &[u8]) -> DomainResult<Vec<TreeEntry>> {
    let mut entries = Vec::new();
    let mut i = 0usize;

    while i < body.len() {
        let mode_end = body[i..]
            .iter()
            .position(|b| *b == b' ')
            .ok_or(DomainError::InvalidTree)?;
        let mode_text = String::from_utf8_lossy(&body[i..i + mode_end]).to_string();
        i += mode_end + 1;

        let mode = u32::from_str_radix(&mode_text, 8)
            .map_err(|_| DomainError::InvalidTree)?;

        let name_end = body[i..]
            .iter()
            .position(|b| *b == 0)
            .ok_or(DomainError::InvalidTree)?;
        let name = String::from_utf8_lossy(&body[i..i + name_end]).to_string();
        i += name_end + 1;

        if i + 20 > body.len() {
            return Err(DomainError::InvalidTree);
        }
        let hash = ObjectId::from_bytes(body[i..i + 20].try_into().unwrap());
        i += 20;

        entries.push(TreeEntry {
            mode,
            name,
            hash,
            is_tree: mode == 0o40000,
        });
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_tree_entries_reads_entries() -> DomainResult<()> {
        let mut body = Vec::new();
        body.extend_from_slice(b"100644 a.txt\0");
        body.extend_from_slice(&[1u8; 20]);
        body.extend_from_slice(b"40000 dir\0");
        body.extend_from_slice(&[2u8; 20]);

        let entries = parse_tree_entries(&body)?;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].mode, 0o100644);
        assert_eq!(entries[0].name, "a.txt");
        assert_eq!(entries[0].hash, ObjectId::from_bytes([1u8; 20]));
        assert!(!entries[0].is_tree);
        assert!(entries[1].is_tree);
        Ok(())
    }

    #[test]
    fn parse_tree_entries_rejects_truncated_hash() {
        let mut body = Vec::new();
        body.extend_from_slice(b"100644 a.txt\0");
        body.extend_from_slice(&[1u8; 10]);

        let err = parse_tree_entries(&body).unwrap_err();
        assert_eq!(err, DomainError::InvalidTree);
    }

    #[test]
    fn format_tree_lines_builds_prefixes() {
        let entries = vec![
            TreeEntry {
                mode: 0o100644,
                name: "a.txt".to_string(),
                hash: ObjectId::from_hex(&"1".repeat(40)).unwrap(),
                is_tree: false,
            },
            TreeEntry {
                mode: 0o40000,
                name: "dir".to_string(),
                hash: ObjectId::from_hex(&"2".repeat(40)).unwrap(),
                is_tree: true,
            },
        ];

        let lines = super::format_tree_lines(&entries, "");
        assert_eq!(lines.len(), 2);
        assert!(lines[0].text.starts_with("|-- a.txt"));
        assert!(lines[1].text.starts_with("`-- dir/"));
        assert_eq!(lines[0].next_prefix, "|   ");
        assert_eq!(lines[1].next_prefix, "    ");
    }
}

pub(crate) struct TreeLine {
    pub(crate) text: String,
    pub(crate) is_tree: bool,
    pub(crate) hash: ObjectId,
    pub(crate) next_prefix: String,
}

pub(crate) fn format_tree_lines(entries: &[TreeEntry], prefix: &str) -> Vec<TreeLine> {
    let total = entries.len();
    let mut lines = Vec::with_capacity(total);

    for (idx, entry) in entries.iter().enumerate() {
        let is_last = idx + 1 == total;
        let branch = if is_last { "`-- " } else { "|-- " };
        let name = if entry.is_tree {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        let kind = if entry.is_tree { "tree" } else { "blob" };
        let text = format!(
            "{}{}{} ({}) {:o} {}",
            prefix,
            branch,
            name,
            kind,
            entry.mode,
            short_hash(&entry.hash.to_hex())
        );
        let next_prefix = if is_last {
            format!("{}    ", prefix)
        } else {
            format!("{}|   ", prefix)
        };

        lines.push(TreeLine {
            text,
            is_tree: entry.is_tree,
            hash: entry.hash.clone(),
            next_prefix,
        });
    }

    lines
}

pub(crate) fn short_hash(hash: &str) -> String {
    if hash.len() <= 7 {
        hash.to_string()
    } else {
        hash[..7].to_string()
    }
}

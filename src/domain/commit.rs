// Como funciona: representa os campos essenciais para serializar e ler um commit.
// Papel no codigo: isola o formato do commit da logica de orquestracao.

use crate::domain::error::{DomainError, DomainResult};
use crate::domain::hash::ObjectId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommitMeta {
    pub(crate) tree: ObjectId,
    pub(crate) parent: Option<ObjectId>,
    pub(crate) author: String,
    pub(crate) committer: String,
    pub(crate) message: String,
    pub(crate) timestamp: String,
}

// Como funciona: monta o conteudo do commit no formato canonico.
// Papel no codigo: permite testar formato sem IO.
pub(crate) fn build_commit_content(commit: &CommitMeta) -> String {
    let parent_line = commit
        .parent
        .as_ref()
        .map(|hash| format!("parent {}\n", hash.to_hex()))
        .unwrap_or_default();

    format!(
        "tree {}\n{}author {} {}\ncommitter {} {}\n\n{}\n",
        commit.tree.to_hex(),
        parent_line,
        commit.author,
        commit.timestamp,
        commit.committer,
        commit.timestamp,
        commit.message
    )
}

// Como funciona: interpreta o payload de um objeto commit (sem header) em CommitMeta.
// Papel no codigo: permite ler historico, mensagens e trees de commits existentes.
pub(crate) fn parse_commit_content(body: &[u8]) -> DomainResult<CommitMeta> {
    let text = std::str::from_utf8(body).map_err(|_| DomainError::InvalidCommit)?;
    let (headers_part, msg_part) = match text.split_once("\n\n") {
        Some((h, m)) => (h, m),
        None => (text, ""),
    };

    let mut tree: Option<ObjectId> = None;
    let mut parent: Option<ObjectId> = None;
    let mut author = String::new();
    let mut committer = String::new();
    let mut timestamp = String::new();

    for line in headers_part.lines() {
        if let Some(tree_hex) = line.strip_prefix("tree ") {
            tree = Some(ObjectId::from_hex(tree_hex.trim()).map_err(|_| DomainError::InvalidCommit)?);
        } else if let Some(parent_hex) = line.strip_prefix("parent ") {
            if parent.is_none() {
                parent = Some(
                    ObjectId::from_hex(parent_hex.trim()).map_err(|_| DomainError::InvalidCommit)?,
                );
            }
        } else if let Some(raw_author) = line.strip_prefix("author ") {
            let (sig, ts) = split_signature_and_timestamp(raw_author);
            author = sig;
            if timestamp.is_empty() {
                timestamp = ts;
            }
        } else if let Some(raw_committer) = line.strip_prefix("committer ") {
            let (sig, ts) = split_signature_and_timestamp(raw_committer);
            committer = sig;
            if !ts.is_empty() {
                timestamp = ts;
            }
        }
    }

    let tree = tree.ok_or(DomainError::InvalidCommit)?;
    let message = msg_part.trim_end_matches(&['\n', '\r'][..]).to_string();

    Ok(CommitMeta {
        tree,
        parent,
        author,
        committer,
        message,
        timestamp,
    })
}

fn split_signature_and_timestamp(raw: &str) -> (String, String) {
    if let Some(end_email) = raw.rfind('>') {
        let sig = raw[..=end_email].trim().to_string();
        let ts = raw[end_email + 1..].trim().to_string();
        return (sig, ts);
    }
    (raw.trim().to_string(), String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_commit_content_without_parent() {
        let commit = CommitMeta {
            tree: ObjectId::from_hex(&"a".repeat(40)).unwrap(),
            parent: None,
            author: "A <a@b>".to_string(),
            committer: "C <c@d>".to_string(),
            message: "msg".to_string(),
            timestamp: "123 +0000".to_string(),
        };

        let content = build_commit_content(&commit);
        assert!(content.starts_with("tree "));
        assert!(!content.contains("parent "));
        assert!(content.contains("author A <a@b> 123 +0000"));
        assert!(content.contains("committer C <c@d> 123 +0000"));
        assert!(content.ends_with("\nmsg\n"));
    }

    #[test]
    fn build_commit_content_with_parent() {
        let commit = CommitMeta {
            tree: ObjectId::from_hex(&"a".repeat(40)).unwrap(),
            parent: Some(ObjectId::from_hex(&"b".repeat(40)).unwrap()),
            author: "A <a@b>".to_string(),
            committer: "C <c@d>".to_string(),
            message: "msg".to_string(),
            timestamp: "456 +0000".to_string(),
        };

        let content = build_commit_content(&commit);
        assert!(content.contains("parent "));
        assert!(content.contains("author A <a@b> 456 +0000"));
        assert!(content.contains("committer C <c@d> 456 +0000"));
    }

    #[test]
    fn parse_commit_content_roundtrip() -> DomainResult<()> {
        let original = CommitMeta {
            tree: ObjectId::from_hex(&"a".repeat(40)).unwrap(),
            parent: Some(ObjectId::from_hex(&"b".repeat(40)).unwrap()),
            author: "Alice <alice@example.com>".to_string(),
            committer: "Alice <alice@example.com>".to_string(),
            message: "feat: checkpoint inicial".to_string(),
            timestamp: "1700000000 +0000".to_string(),
        };

        let raw = build_commit_content(&original);
        let parsed = parse_commit_content(raw.as_bytes())?;
        assert_eq!(parsed, original);
        Ok(())
    }
}

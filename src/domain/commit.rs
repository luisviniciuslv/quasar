// Como funciona: representa os campos essenciais para serializar um commit.
// Papel no codigo: isola o formato do commit da logica de orquestracao.

use crate::domain::hash::ObjectId;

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
}

use std::io;
use std::path::Path;
// Papel no codigo: centraliza o fluxo de show-tree fora da camada CLI.

use crate::repo::objects::ler_objeto;
use crate::domain::hash::ObjectId;
use crate::domain::object::split_object;
use crate::domain::tree::{parse_tree_entries, format_tree_lines, short_hash};
use crate::services::error_map::domain_error_to_io;
use crate::services::refs_service::{read_head_ref, read_hash_from_file, read_commit_tree};

// Como funciona: valida args, resolve hash e imprime a arvore.
// Papel no codigo: fluxo principal do comando `show-tree`.
pub(crate) fn run_show_tree(args: Vec<String>) -> io::Result<()> {
    if args.len() > 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use: quasar show-tree [hash]",
        ));
    }

    let tree_id = if let Some(hash) = args.get(0) {
        resolve_tree_hash_from_object(hash)?
    } else {
        resolve_head_tree_hash()?
    };

    println!(". (tree {})", short_hash(&tree_id.to_hex()));
    print_tree(&tree_id, "")?;
    Ok(())
}

fn resolve_head_tree_hash() -> io::Result<ObjectId> {
    let head_ref = read_head_ref()?;
    let commit_id_opt = if let Some(ref_path) = &head_ref {
        read_hash_from_file(ref_path)?
    } else {
        read_hash_from_file(Path::new(".quasar/HEAD"))?
    };

    let commit_id = commit_id_opt.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "HEAD nao aponta para commit")
    })?;

    resolve_tree_hash_from_object(&commit_id.to_hex())
}

fn resolve_tree_hash_from_object(hash: &str) -> io::Result<ObjectId> {
    let obj_id = ObjectId::from_hex(hash).map_err(domain_error_to_io)?;
    let data = ler_objeto(&obj_id)?;
    let (obj_type, _body) = split_object(&data).map_err(domain_error_to_io)?;
    match obj_type.as_str() {
        "tree" => Ok(obj_id),
        "commit" => {
            let tree_id = read_commit_tree(&obj_id)?;
            Ok(tree_id)
        },
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Hash nao aponta para tree ou commit",
        )),
    }
}

fn print_tree(hash: &ObjectId, prefix: &str) -> io::Result<()> {
    let data = ler_objeto(hash)?;
    let (obj_type, body) = split_object(&data).map_err(domain_error_to_io)?;
    if obj_type != "tree" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Objeto nao e tree"));
    }

    let entries = parse_tree_entries(body).map_err(domain_error_to_io)?;
    let lines = format_tree_lines(&entries, prefix);
    for line in lines {
        println!("{}", line.text);
        if line.is_tree {
            print_tree(&line.hash, &line.next_prefix)?;
        }
    }

    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_object_reads_header_and_body() -> io::Result<()> {
        let mut data = Vec::new();
        data.extend_from_slice(b"tree 3\0");
        data.extend_from_slice(b"abc");

        let (obj_type, body) = split_object(&data).map_err(domain_error_to_io)?;
        assert_eq!(obj_type, "tree");
        assert_eq!(body, b"abc");
        Ok(())
    }

    #[test]
    fn parse_tree_entries_reads_single_entry() -> io::Result<()> {
        let mut body = Vec::new();
        body.extend_from_slice(b"100644 a.txt\0");
        body.extend_from_slice(&[1u8; 20]);

        let entries = parse_tree_entries(&body).map_err(domain_error_to_io)?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "a.txt");
        assert_eq!(entries[0].mode, 0o100644);
        Ok(())
    }

}

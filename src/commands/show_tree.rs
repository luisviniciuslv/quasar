use std::io;
use std::path::Path;
use crate::utils::ler_objeto;
use crate::commands::commit::{read_commit_tree, read_head_ref, read_hash_from_file, is_hash_hex};

pub fn show_tree(args: Vec<String>) -> io::Result<()> {
    if args.len() > 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Use: quasar show-tree [hash]",
        ));
    }

    let tree_hash = if let Some(hash) = args.get(0) {
        resolve_tree_hash_from_object(hash)?
    } else {
        resolve_head_tree_hash()?
    };

    println!(". (tree {})", short_hash(&tree_hash));
    print_tree(&tree_hash, "")?;
    Ok(())
}

fn resolve_head_tree_hash() -> io::Result<String> {
    let head_ref = read_head_ref()?;
    let commit_hash = if let Some(ref_path) = &head_ref {
        read_hash_from_file(ref_path)?
    } else {
        read_hash_from_file(Path::new(".quasar/HEAD"))?
    };

    let commit_hash = commit_hash.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "HEAD nao aponta para commit")
    })?;

    resolve_tree_hash_from_object(&commit_hash)
}

fn resolve_tree_hash_from_object(hash: &str) -> io::Result<String> {
    if !is_hash_hex(hash) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "Hash invalido"));
    }

    let data = ler_objeto(hash)?;
    let (obj_type, _body) = split_object(&data)?;

    match obj_type.as_str() {
        "tree" => Ok(hash.to_string()),
        "commit" => read_commit_tree(hash),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Hash nao aponta para tree ou commit",
        )),
    }
}

fn print_tree(hash: &str, prefix: &str) -> io::Result<()> {
    let data = ler_objeto(hash)?;
    let (obj_type, body) = split_object(&data)?;
    if obj_type != "tree" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Objeto nao e tree"));
    }

    let entries = parse_tree_entries(body)?;
    let total = entries.len();
    for (idx, entry) in entries.iter().enumerate() {
        let is_last = idx + 1 == total;
        let branch = if is_last { "`-- " } else { "|-- " };
        let name = if entry.is_tree {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        let kind = if entry.is_tree { "tree" } else { "blob" };
        println!(
            "{}{}{} ({}) {:o} {}",
            prefix,
            branch,
            name,
            kind,
            entry.mode,
            short_hash(&entry.hash_hex)
        );
        if entry.is_tree {
            let next_prefix = if is_last {
                format!("{}    ", prefix)
            } else {
                format!("{}|   ", prefix)
            };
            print_tree(&entry.hash_hex, &next_prefix)?;
        }
    }

    Ok(())
}

struct TreeEntry {
    mode: u32,
    name: String,
    hash_hex: String,
    is_tree: bool,
}

fn parse_tree_entries(body: &[u8]) -> io::Result<Vec<TreeEntry>> {
    let mut entries = Vec::new();
    let mut i = 0usize;

    while i < body.len() {
        let mode_end = body[i..]
            .iter()
            .position(|b| *b == b' ')
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Tree invalida"))?;
        let mode_text = String::from_utf8_lossy(&body[i..i + mode_end]).to_string();
        i += mode_end + 1;

        let mode = u32::from_str_radix(&mode_text, 8)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Tree invalida"))?;

        let name_end = body[i..]
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Tree invalida"))?;
        let name = String::from_utf8_lossy(&body[i..i + name_end]).to_string();
        i += name_end + 1;

        if i + 20 > body.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Tree invalida"));
        }
        let hash_hex = hex::encode(&body[i..i + 20]);
        i += 20;

        entries.push(TreeEntry {
            mode,
            name,
            hash_hex,
            is_tree: mode == 0o40000,
        });
    }

    Ok(entries)
}

fn split_object(data: &[u8]) -> io::Result<(String, &[u8])> {
    let null_pos = data
        .iter()
        .position(|b| *b == 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"))?;
    let header = std::str::from_utf8(&data[..null_pos])
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"))?;

    let mut parts = header.splitn(2, ' ');
    let obj_type = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"))?;
    let size_str = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"))?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"))?;

    let body = &data[null_pos + 1..];
    if body.len() != declared {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Objeto invalido"));
    }

    Ok((obj_type.to_string(), body))
}

fn short_hash(hash: &str) -> String {
    if hash.len() <= 7 {
        hash.to_string()
    } else {
        hash[..7].to_string()
    }
}

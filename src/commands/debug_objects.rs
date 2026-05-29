use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use crate::repository::read_index;
use crate::repo::objects::ler_objeto;
use crate::domain::hash::ObjectId;

pub fn debug_objects(_args: Vec<String>) -> io::Result<()> {
    let src_repo = Path::new(".quasar");
    let dst_repo = Path::new(".quasar-debug");
    let src_objects = src_repo.join("objects");
    let dst_objects = dst_repo.join("objects");

    if !src_repo.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Repositorio .quasar nao encontrado",
        ));
    }

    if dst_repo.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            ".quasar-debug ja existe",
        ));
    }

    fs::create_dir_all(dst_repo)?;
    copy_quasar_tree(src_repo, dst_repo)?;
    copy_objects_uncompressed(&src_objects, &dst_objects)?;
    dump_objects_to_files(&src_objects, &dst_repo.join("objects-text"))?;
    dump_index_to_file(&dst_repo.join("index.txt"))?;

    println!("Repositorio debug criado em {:?}", dst_repo);

    Ok(())
}

fn copy_quasar_tree(src: &Path, dst: &Path) -> io::Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy() == "objects" {
            continue;
        }

        let target = dst.join(&name);
        if path.is_dir() {
            fs::create_dir_all(&target)?;
            copy_quasar_tree(&path, &target)?;
        } else if path.is_file() {
            fs::copy(&path, &target)?;
        }
    }

    Ok(())
}

fn copy_objects_uncompressed(src: &Path, dst: &Path) -> io::Result<()> {
    if !src.exists() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Diretorio de objetos nao encontrado",
        ));
    }

    let roots = object_roots(src)?;
    for (label, root) in roots {
        let target_root = if label == "legacy" { dst.to_path_buf() } else { dst.join(&label) };
        fs::create_dir_all(&target_root)?;

        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            let dir_path = entry.path();
            if !dir_path.is_dir() {
                continue;
            }

            let dir_name = entry.file_name().to_string_lossy().to_string();
            if dir_name == "tmp" {
                continue;
            }
            let target_dir = target_root.join(&dir_name);
            fs::create_dir_all(&target_dir)?;

            for obj_entry in fs::read_dir(&dir_path)? {
                let obj_entry = obj_entry?;
                let obj_path = obj_entry.path();
                if !obj_path.is_file() {
                    continue;
                }

                let file_name = obj_entry.file_name().to_string_lossy().to_string();
                let hash_str = format!("{}{}", dir_name, file_name);
                let hash = ObjectId::from_hex(&hash_str)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                let data = ler_objeto(&hash)?;
                let target_path = target_dir.join(&file_name);
                fs::write(target_path, data)?;
            }
        }
    }

    Ok(())
}

fn dump_objects_to_files(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    let roots = object_roots(src)?;
    for (label, root) in roots {
        let dst_root = if label == "legacy" { dst.to_path_buf() } else { dst.join(&label) };
        fs::create_dir_all(&dst_root)?;

        let mut dir_names = Vec::new();
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.path().is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name == "tmp" {
                    continue;
                }
                dir_names.push(name);
            }
        }
        dir_names.sort();

        for dir_name in dir_names {
            let dir_path = root.join(&dir_name);
            let dst_dir = dst_root.join(&dir_name);
            fs::create_dir_all(&dst_dir)?;
            let mut file_names = Vec::new();
            for obj_entry in fs::read_dir(&dir_path)? {
                let obj_entry = obj_entry?;
                if obj_entry.path().is_file() {
                    file_names.push(obj_entry.file_name().to_string_lossy().to_string());
                }
            }
            file_names.sort();

            for file_name in file_names {
                let hash_str = format!("{}{}", dir_name, file_name);
                let hash = ObjectId::from_hex(&hash_str)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
                let data = ler_objeto(&hash)?;
                let target_path = dst_dir.join(format!("{}.txt", file_name));
                dump_object_to_file(&hash_str, &data, &target_path)?;
            }
        }
    }

    Ok(())
}

fn dump_object_to_file(hash: &str, data: &[u8], target_path: &Path) -> io::Result<()> {
    let mut output = String::new();
    let Some((obj_type, body)) = split_object(data) else {
        output.push_str(&format!("== {} ==\n", hash));
        output.push_str("Objeto invalido (sem header)\n");
        fs::write(target_path, output)?;
        return Ok(());
    };

    output.push_str(&format!("== {} ({}) ==\n", hash, obj_type));
    match obj_type {
        "commit" => dump_text_body(body, &mut output),
        "blob" => dump_text_body(body, &mut output),
        "tree" => dump_tree_body(body, &mut output),
        _ => dump_hex_body(body, &mut output),
    }
    fs::write(target_path, output)?;
    Ok(())
}

fn split_object(data: &[u8]) -> Option<(&str, &[u8])> {
    let null_pos = data.iter().position(|b| *b == 0)?;
    let header = std::str::from_utf8(&data[..null_pos]).ok()?;
    let mut parts = header.splitn(2, ' ');
    let obj_type = parts.next()?;
    let _size = parts.next()?;
    Some((obj_type, &data[null_pos + 1..]))
}

fn dump_text_body(body: &[u8], output: &mut String) {
    match String::from_utf8(body.to_vec()) {
        Ok(text) => output.push_str(&text),
        Err(_) => dump_hex_body(body, output),
    }
}

fn dump_tree_body(body: &[u8], output: &mut String) {
    let mut i = 0usize;
    while i < body.len() {
        let mode_end = match body[i..].iter().position(|b| *b == b' ') {
            Some(pos) => i + pos,
            None => break,
        };
        let mode = String::from_utf8_lossy(&body[i..mode_end]).to_string();
        i = mode_end + 1;

        let name_end = match body[i..].iter().position(|b| *b == 0) {
            Some(pos) => i + pos,
            None => break,
        };
        let name = String::from_utf8_lossy(&body[i..name_end]).to_string();
        i = name_end + 1;

        if i + 20 > body.len() {
            break;
        }
        let hash_hex = hex::encode(&body[i..i + 20]);
        i += 20;

        output.push_str(&format!("{} {} {}\n", mode, hash_hex, name));
    }
}

fn dump_hex_body(body: &[u8], output: &mut String) {
    for chunk in body.chunks(16) {
        let hex = chunk
            .iter()
            .map(|b| format!("{:02x}", b))
            .collect::<Vec<_>>()
            .join(" ");
        output.push_str(&hex);
        output.push('\n');
    }
}

fn dump_index_to_file(target_path: &Path) -> io::Result<()> {
    let mut entries = read_index()?;
    entries.sort_by(|a, b| a.path.cmp(&b.path));

    let mut output = String::new();
    if entries.is_empty() {
        output.push_str("Index vazio\n");
        fs::write(target_path, output)?;
        return Ok(());
    }

    for entry in entries {
        let hash_hex = entry.hash.to_hex();
        output.push_str(&format!(
            "{:06o} {} {} {} {}\n",
            entry.mode, entry.mtime_secs, entry.size, hash_hex, entry.path
        ));
    }

    fs::write(target_path, output)
}

fn object_roots(src: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let types = ["blobs", "trees", "commits"];
    let mut roots = Vec::new();
    let mut typed = false;

    for name in types {
        let dir = src.join(name);
        if dir.exists() {
            typed = true;
            roots.push((name.to_string(), dir));
        }
    }

    if typed {
        return Ok(roots);
    }

    Ok(vec![("legacy".to_string(), src.to_path_buf())])
}

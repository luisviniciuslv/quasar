use std::io;
use crate::services::show_tree_service::run_show_tree;

pub fn show_tree(args: Vec<String>) -> io::Result<()> {
    run_show_tree(args)
}

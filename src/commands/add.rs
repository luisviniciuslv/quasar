use std::io;
use crate::services::add_service::run_add;

pub fn add(args: Vec<String>) -> io::Result<()> {
    run_add(args)
}

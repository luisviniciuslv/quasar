use std::io;
use crate::services::diff_service::run_diff;

pub fn diff(args: Vec<String>) -> io::Result<()> {
    run_diff(args)
}

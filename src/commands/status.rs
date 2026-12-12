use std::io;
use crate::services::status_service::run_status;

pub fn status(args: Vec<String>) -> io::Result<()> {
    run_status(args)
}

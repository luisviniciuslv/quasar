use std::io;
use crate::services::log_service::run_log;

pub fn log(args: Vec<String>) -> io::Result<()> {
    run_log(args)
}

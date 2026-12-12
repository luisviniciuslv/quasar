use std::io;
use crate::services::convert_service::run_convert;

pub fn convert(args: Vec<String>) -> io::Result<()> {
    run_convert(args)
}

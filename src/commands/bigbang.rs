use std::io;
use crate::services::bigbang_service::run_bigbang;

pub fn bigbang(args: Vec<String>) -> io::Result<()> {
    run_bigbang(args)
}

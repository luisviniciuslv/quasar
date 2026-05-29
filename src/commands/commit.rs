use std::io;
use crate::services::commit_service::run_commit;

pub fn commit(args: Vec<String>) -> io::Result<()> {
    run_commit(args)
}

use std::sync::Mutex;

pub static CWD_LOCK: Mutex<()> = Mutex::new(());

pub fn lock_cwd() -> std::sync::MutexGuard<'static, ()> {
	match CWD_LOCK.lock() {
		Ok(guard) => guard,
		Err(poisoned) => poisoned.into_inner(),
	}
}

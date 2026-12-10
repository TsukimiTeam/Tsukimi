use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::process::{Child, Command};

pub(super) fn configure(command: &mut Command) {
    command.process_group(0);
}

pub(super) fn process_path(path: &Path) -> PathBuf {
    path.to_owned()
}
pub(super) struct Group {
    pid: i32,
}
impl Group {
    pub(super) fn attach(child: &Child) -> io::Result<Self> {
        let pid = child
            .id()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Child no longer running"))?;
        Ok(Self { pid: pid as i32 })
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        unsafe { libc::kill(-self.pid, libc::SIGKILL) };
    }
}

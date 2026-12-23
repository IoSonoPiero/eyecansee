//! `LIST -a` of the fake FTP server (`super`), as vsftpd answers it with `force_dot_files` off,
//! its default (seen on vsftpd 3.0.3 in podman, 19/12): the lines "." and "..", then every item,
//! the names that begin with a dot too; refused in `NO_A`.

use super::{Kind, NO_A, Seen, line};

impl Seen {
    /// The answer to `LIST -a <path>`: its lines, or the refusal.
    pub(super) fn list_all(&self, path: &str) -> Result<String, &'static str> {
        let dir = self.folder(path).ok_or("550 no such folder")?;
        if dir == NO_A {
            return Err("501 options not understood");
        }
        let dots = [".", ".."].map(|name| line(&dir, name, &Kind::Dir));
        let items = self.children(&dir).into_iter().filter(|(_, kind)| !(super::broken::off(&dir) && self.dangling(kind))).map(|(name, kind)| line(&dir, &name, kind));
        Ok(dots.into_iter().chain(items).collect())
    }
}

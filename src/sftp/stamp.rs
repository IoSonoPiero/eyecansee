//! The size and the date of one file (`Store::stamp`).

use super::Server;
use crate::source::Error;

impl Server {
    pub(crate) async fn size_and_date(&self, path: &str) -> Result<(u64, String), Error> {
        let a = self.stat(path).await?;
        Ok((a.size.unwrap_or(0), a.mtime.map(|t| t.to_string()).unwrap_or_default()))
    }
}

//! The size and the date of a file as its place gives them now, asked of the file itself and never
//! by reading its folder: what a save looks at before it puts another file in its place
//! (`replace::seen`).

use super::{Error, Store, dal};

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Stamp {
    /// `None`: an FTP server that does not tell sizes.
    pub size: Option<u64>,
    /// As the place writes it; empty when it gives none.
    pub modified: String,
}

impl Store {
    pub(crate) async fn stamp(&self, path: &str) -> Result<Stamp, Error> {
        crate::place_watch::watched(self.place(path), async {
            let (size, modified) = match self {
                Store::Dal(op) => dal::size_and_date(op, path).await?,
                Store::Mtp(phone) => phone.size_and_date_of(path).await?,
                Store::Sftp(server) => server.size_and_date(path).await?,
                Store::Ftp(server) => return server.size_and_date(path).await.map(|(size, modified)| Stamp { size, modified }),
            };
            Ok(Stamp { size: Some(size), modified })
        })
        .await
    }
}

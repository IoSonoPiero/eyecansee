//! The age format with a password, on the `age` crate: writing (`seal`) and reading (`open`). The
//! password goes through scrypt (256 MiB, about a second); the contents are in pieces of 64 KiB, each
//! encrypted and authenticated with its place, the last one marked: a byte changed, a piece moved
//! or a file cut short are refused.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub(crate) use age::secrecy::SecretString;
use age::stream::{StreamReader, StreamWriter};
use age::{DecryptError, Decryptor, Encryptor, scrypt};

use super::Error;

/// scrypt's work for a new file, 2^18, as the `age` program uses: always the same, not measured on
/// this computer, so that a slower one opens the file too.
pub(super) const WORK: u8 = 18;
/// The most accepted when reading, as `age`: 2^22, 4 GiB of memory. A file can ask for any number.
const MOST_WORK: u8 = 22;

/// How every version of the format starts, and the one there is.
const ANY: &[u8] = b"age-encryption.org/";
const V1: &[u8] = b"age-encryption.org/v1\n";
/// The header ends with this line, and a code of `HEADER_CODE` characters; one of a password is about
/// 200 bytes. The library reads one, and that line, as long as the file says: both looked for in the
/// first bytes only.
const HEADER_END: &[u8] = b"\n--- ";
const HEADER_CODE: usize = 43;
const HEADER_MOST: u64 = 16 * 1024;

/// Whether `path` is a file, not a link, that starts as the format does. Read in part only; one that
/// cannot be read is left to who reads it whole.
pub(super) fn is_sealed(path: &Path) -> bool {
    let mut start = [0; ANY.len()];
    path.symlink_metadata().is_ok_and(|m| m.is_file()) && File::open(path).and_then(|mut f| f.read_exact(&mut start)).is_ok() && start == ANY
}

/// About the size of `plain` bytes encrypted: 16 bytes more every 64 KiB, and the header.
pub(super) fn sealed_size(plain: u64) -> u64 {
    plain + (plain / (64 * 1024) + 1) * 16 + 512
}

/// What is written to the answer goes encrypted to `out`; `finish` ends it (without, the file is
/// refused as cut short).
pub(super) fn seal<W: Write>(out: W, password: &SecretString, work: u8) -> Result<StreamWriter<W>, Error> {
    let mut recipient = scrypt::Recipient::new(password.clone());
    recipient.set_work_factor(work);
    let encryptor = Encryptor::with_recipients(std::iter::once(&recipient as _)).map_err(|e| Error::Write(io::Error::other(e.to_string())))?;
    encryptor.wrap_output(out).map_err(Error::Write)
}

/// The contents of the encrypted `path`: the password tried and the end of the file looked at (one
/// cut short is refused here, before anything of it is written elsewhere).
pub(super) fn open(path: &Path, password: &SecretString) -> Result<Plain, Error> {
    let read = |e| Error::Read(path.into(), e);
    let mut file = File::open(path).map_err(read)?;
    let size = file.metadata().map_err(read)?.len();
    let mut start = Vec::new();
    (&file).take(HEADER_MOST).read_to_end(&mut start).map_err(read)?;
    file.rewind().map_err(read)?;
    if !start.starts_with(V1) {
        return Err(if start.starts_with(ANY) { Error::NewerAge } else { Error::NotAge });
    }
    let end = start.windows(HEADER_END.len()).position(|w| w == HEADER_END);
    if end.and_then(|i| start.get(i + HEADER_END.len() + HEADER_CODE)) != Some(&b'\n') {
        return Err(Error::Damaged(0));
    }
    let decryptor = Decryptor::new_buffered(BufReader::new(file)).map_err(|e| refused(e, path))?;
    if !decryptor.is_scrypt() {
        return Err(Error::NotPassword);
    }
    let mut identity = scrypt::Identity::new(password.clone());
    identity.set_max_work_factor(MOST_WORK);
    let mut inner = decryptor.decrypt(std::iter::once(&identity as _)).map_err(|e| refused(e, path))?;
    let len = inner.seek(SeekFrom::End(0)).map_err(|e| read_error(e, path, size))?;
    Ok(Plain { inner, len, at: len, pos: 0 })
}

/// Why the header was refused.
fn refused(e: DecryptError, path: &Path) -> Error {
    match e {
        DecryptError::DecryptionFailed | DecryptError::KeyDecryptionFailed => Error::WrongPassword,
        DecryptError::ExcessiveWork { .. } => Error::TooMuchWork,
        DecryptError::NoMatchingKeys => Error::NotPassword,
        DecryptError::Io(e) => read_error(e, path, 0),
        _ => Error::Damaged(0),
    }
}

/// A failed read of the contents of `path`, `at` bytes from their start: damaged, or not read by
/// the system.
pub(super) fn read_error(e: io::Error, path: &Path, at: u64) -> Error {
    match e.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => Error::Damaged(at),
        _ => Error::Read(path.into(), e),
    }
}

/// The contents of an encrypted file, read from any place. Nothing is read past their end: the
/// library panics there, and an archive made on purpose can point anywhere.
pub(super) struct Plain {
    inner: StreamReader<BufReader<File>>,
    len: u64,
    /// Where `inner` is, and where the next read is wanted.
    at: u64,
    pos: u64,
}

impl Plain {
    pub(super) fn len(&self) -> u64 {
        self.len
    }
}

impl Read for Plain {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let most = buf.len().min(usize::try_from(self.len.saturating_sub(self.pos)).unwrap_or(usize::MAX));
        if most == 0 {
            return Ok(0);
        }
        if self.at != self.pos {
            self.at = self.inner.seek(SeekFrom::Start(self.pos))?;
        }
        let n = self.inner.read(&mut buf[..most])?;
        self.at += n as u64;
        self.pos = self.at;
        Ok(n)
    }
}

impl Seek for Plain {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let to = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        };
        self.pos = to.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

//! The OCR engine's side in EyeCanSee on Windows, with a pretend engine: a batch file that cmd.exe runs
//! alone, as the job the engine is held in (`win_job`, tried in `occt_engine::win_tests`) lets no other
//! program in. It does not read its standard input. Every text here is made up.

use std::os::windows::fs::OpenOptionsExt;

use image::{GrayImage, Luma};

use super::*;
use crate::test_folders::Scratch;
use crate::test_wait::Wait;

/// The pretend engine that never ends: it keeps the file `lock`, next to it, open for as long as it runs.
const ENDLESS: &str = "(for /l %%i in (1,0,2) do @set I=%%i) > \"%~dp0lock\"";

/// A folder whose name has a space and letters no code page has together, with the pretend engine, which
/// runs `script`, and the language `ita` (not a real one).
struct Fake {
    _scratch: Scratch,
    dir: PathBuf,
    engine: Engine,
}

impl Fake {
    fn new(name: &str, script: &str) -> Fake {
        let scratch = Scratch::new(&format!("eyecansee-ocr-engine-win-{name}"));
        let dir = scratch.join("made up \u{e8} \u{65e5}\u{672c}");
        std::fs::create_dir(&dir).unwrap();
        let program = dir.join("tesseract.cmd");
        std::fs::write(&program, format!("@echo off\r\n{script}\r\n")).unwrap();
        std::fs::write(dir.join("ita.traineddata"), b"not a real one").unwrap();
        Fake { _scratch: scratch, dir, engine: Engine { program, cap: MEMORY_CAP, wait, bmp: true } }
    }

    fn text(&self, side: u32, cancel: &AtomicBool) -> Result<String, Error> {
        let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(side, side, Luma([255])));
        self.engine.text(Page { image: &image, dpi: 300 }, Languages { folder: &self.dir, names: &["ita".into()] }, cancel)
    }

    /// Whether the engine of `ENDLESS` is running: nobody else opens a file it writes, asked for it alone.
    fn running(&self) -> bool {
        let lock = self.dir.join("lock");
        lock.exists() && std::fs::OpenOptions::new().write(true).share_mode(0).open(lock).is_err()
    }
}

/// Started in the folder of its languages, whatever its name; the lines of its text end as elsewhere. A small
/// even page is read one and a half times as large.
#[test]
fn a_text_comes_back() {
    let f = Fake::new("text", "if not exist ita.traineddata exit 9\r\n>args echo %*\r\necho One line\r\necho(\r\necho made   up");
    assert_eq!(f.text(8, &AtomicBool::new(false)), Ok("One line\n\nmade up".into()));
    let args = std::fs::read_to_string(f.dir.join("args")).unwrap().replace('"', "");
    assert_eq!(args.trim(), "- - --tessdata-dir . --dpi 450 -l ita -c preserve_interword_spaces=1 -c tessedit_create_txt=1 -c tessedit_create_tsv=1");
}

/// What it says when it goes wrong, out of memory as a program made with MSVC says it.
#[test]
fn ended_wrong() {
    let never = AtomicBool::new(false);
    let (id, detail) = Fake::new("wrong", ">&2 echo Error during processing.\r\nexit 1").text(8, &never).unwrap_err();
    assert!(id == FAILED && detail.contains("Error during processing."), "{id} {detail}");
    assert_eq!(Fake::new("memory", ">&2 echo exception: bad allocation\r\nexit 1").text(8, &never), Err((TOO_LARGE, String::new())));
}

/// Cancel stops an engine at work, also one that does not read a picture larger than a pipe holds.
#[test]
fn cancelled() {
    let (f, cancel) = (Fake::new("cancel", ENDLESS), AtomicBool::new(false));
    let wait = Wait::new();
    std::thread::scope(|s| {
        s.spawn(|| {
            wait.until("the pretend engine at work", || f.running());
            cancel.store(true, Ordering::Relaxed);
        });
        assert_eq!(f.text(1000, &cancel), Err((CANCELLED, String::new())));
    });
    assert!(!f.running(), "the engine is still there");
}

/// One that never ends is stopped after its time.
#[test]
fn stopped_after_its_time() {
    let mut f = Fake::new("slow", ENDLESS);
    f.engine.wait = |_| Duration::from_millis(1);
    assert_eq!(f.text(8, &AtomicBool::new(false)), Err((TIMEOUT, String::new())));
    assert!(!f.running(), "the engine is still there");
}

//! Printing on Windows (#385, feature `print`): the classic print window of Windows
//! (`PrintDlgExW`), then each chosen image drawn with GDI on the printer it returns, one a sheet,
//! the sheet turned like the image (`ResetDCW` with the orientation in the printer's settings
//! before each page), the image whole and centred in the area the printer prints on
//! or as chosen (`print_layout::place_at`, with the area read back from the printer after the turn); a
//! PDF's page at its true size at first, past that area if it is larger.
//! Copies and collation are the driver's (`PD_USEDEVMODECOPIESANDCOLLATE`). The arithmetic without
//! the system's calls is in `print_win_page`, with its tests.
//!
//! Blocking: the window is modal to the main window and the pages are drawn on the calling
//! thread, so it is called from a thread of its own, never from the interface's.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_CANCELLED, GetLastError, GlobalFree, HGLOBAL};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DEVMODEW, DIB_RGB_COLORS, DM_ORIENTATION, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DeleteDC,
    GDI_ERROR, GetDeviceCaps, HALFTONE, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY,
    PHYSICALWIDTH, ResetDCW, SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits, VERTRES,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, PD_NOCURRENTPAGE, PD_NOPAGENUMS, PD_NOSELECTION, PD_PAGENUMS, PD_RESULT_PRINT, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE,
    PDERR_NODEFAULTPRN, PRINTDLGEXW, PRINTPAGERANGE, PrintDlgExW, START_PAGE_GENERAL,
};

use crate::print::{Outcome, Picture, Stop};
use crate::print_layout::{Orientation, Paper, Placed, natural_dpi, orientation, place_at};
use crate::print_win_page::{Caps, Target, bitmap_rows, chosen, sheet, target_scaled};

/// The most ranges of pages the window takes ("1-3, 5, 7-9" is three).
const MAX_RANGES: usize = 32;

/// The print window for `count` images, then the chosen ones printed: `chosen_pages` is told how
/// many and `seen` the paper, once, right after the window; `load(i)` gives the image `i` (from 0), only for the chosen
/// ones, one at a time, `None` when it cannot be read (counted in `unreadable`, no sheet for it).
/// `doc_name` is the name of the job in the printer's queue, and the file name "Microsoft Print to
/// PDF" suggests. `_stop` is not looked at: the sheets are on their way one by one.
pub fn print_pages(doc_name: &str, count: usize, chosen_pages: impl FnOnce(usize), seen: impl FnOnce(Paper), load: impl FnMut(usize) -> Option<Picture>, _stop: &Stop) -> Outcome {
    if count == 0 {
        chosen_pages(0);
        return Outcome::Printed { pages: 0, unreadable: 0 };
    }
    let _com = Com::init();
    let n = u32::try_from(count).unwrap_or(u32::MAX);
    let mut ranges = [PRINTPAGERANGE { nFromPage: 1, nToPage: n }; MAX_RANGES];
    let mut pd = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: crate::system_theme::caption::handle(),
        // The pages are chosen in EyeCanSee's window, before this one (PS4): the field for them is
        // off here. The ranges are read all the same, should a window offer them.
        Flags: PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION | PD_NOCURRENTPAGE | PD_NOPAGENUMS,
        nMaxPageRanges: MAX_RANGES as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: n,
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    // SAFETY: `pd` is filled as the function wants it: its size, the main window as owner (alive
    // while the app runs; `PrintDlgExW` refuses a null one with E_HANDLE), the ranges' array and
    // how many it holds; what it returns is freed by `Handles`.
    let hr = unsafe { PrintDlgExW(&mut pd) };
    let handles = Handles { dev_mode: pd.hDevMode, dev_names: pd.hDevNames, dc: pd.hDC };
    if hr < 0 {
        // SAFETY: no arguments; the error of the last common dialog on this thread.
        let code = unsafe { CommDlgExtendedError() };
        log!("print: PrintDlgExW 0x{:08x}, dialog error {code}", hr as u32);
        return match code {
            PDERR_NODEFAULTPRN => Outcome::NoPrinter,
            _ => Outcome::Failed(format!("0x{:08x}", hr as u32)),
        };
    }
    log!("print: window {} flags 0x{:x} ranges {}", pd.dwResultAction, pd.Flags, pd.nPageRanges);
    // Cancel, or Apply (the settings kept, nothing printed).
    if pd.dwResultAction != PD_RESULT_PRINT {
        return Outcome::Cancelled;
    }
    if pd.hDC.is_null() {
        return Outcome::Failed("PrintDlgEx: no printer device context".into());
    }
    let typed: Vec<(u32, u32)> = ranges[..(pd.nPageRanges as usize).min(MAX_RANGES)].iter().map(|r| (r.nFromPage, r.nToPage)).collect();
    let pages = chosen((pd.Flags & PD_PAGENUMS != 0).then_some(&typed[..]), count);
    chosen_pages(pages.len());
    if let Some(sheet) = sheet(&caps(handles.dc)) {
        seen(Paper::of(&sheet));
    }
    let printer = crate::print_win_queue::printer(handles.dev_names);
    let mut job = Job { dc: handles.dc, name: doc_name, printer, id: 0, printed: 0, unreadable: 0 };
    let r = job.print(handles.dev_mode, &pages, load);
    job.end(r)
}

/// The printer's handles the print window returns, freed at the end.
struct Handles {
    dev_mode: HGLOBAL,
    dev_names: HGLOBAL,
    dc: HDC,
}

impl Drop for Handles {
    fn drop(&mut self) {
        // SAFETY: each is null or what `PrintDlgExW` allocated for us, freed once.
        unsafe {
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            for h in [self.dev_mode, self.dev_names] {
                if !h.is_null() {
                    GlobalFree(h);
                }
            }
        }
    }
}

/// COM on this thread for the print window, single-threaded as for any window; undone at the end
/// only if this call did it.
struct Com(bool);

impl Com {
    fn init() -> Com {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: no pointers; paired with `CoUninitialize` in `drop` when it succeeds.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: this thread's own successful `CoInitializeEx`.
            unsafe { windows::Win32::System::Com::CoUninitialize() };
        }
    }
}

/// A print job on the printer's device context: the document starts with the first image that
/// can be read, so that a print of images none of which can be read leaves nothing in the queue.
struct Job<'a> {
    dc: HDC,
    name: &'a str,
    /// The printer's name, to ask its queue about the job.
    printer: Vec<u16>,
    /// The job in the queue; 0 until the document is started.
    id: u32,
    printed: usize,
    unreadable: usize,
}

/// A step of GDI that failed, with Windows's error code just after it.
struct Fault {
    step: &'static str,
    code: u32,
}

impl Job<'_> {
    fn print(&mut self, dev_mode: HGLOBAL, pages: &[usize], mut load: impl FnMut(usize) -> Option<Picture>) -> Result<(), Fault> {
        // SAFETY: the printer's settings from the print window, locked while the pages are
        // printed and unlocked below; null when Windows gave none (then the sheet is not turned).
        let dm = unsafe { GlobalLock(dev_mode) } as *mut DEVMODEW;
        let r = self.pages(dm, pages, &mut load);
        if !dm.is_null() {
            // SAFETY: locked above.
            unsafe { GlobalUnlock(dev_mode) };
        }
        r
    }

    fn pages(&mut self, dm: *mut DEVMODEW, pages: &[usize], load: &mut impl FnMut(usize) -> Option<Picture>) -> Result<(), Fault> {
        // The orientation chosen in the window, for square images.
        // SAFETY: `dm` is null or the locked settings, a whole DEVMODEW followed by the driver's
        // bytes; the orientation is in the first member of its union for printers.
        let chosen = (!dm.is_null()).then(|| unsafe { (*dm).Anonymous1.Anonymous1.dmOrientation });
        for &i in pages {
            let Some(picture) = load(i) else {
                self.unreadable += 1;
                continue;
            };
            let (w, h) = picture.pixels.dimensions();
            if !dm.is_null() {
                let turn = match orientation(w, h) {
                    Some(Orientation::Landscape) => DMORIENT_LANDSCAPE as i16,
                    Some(Orientation::Portrait) => DMORIENT_PORTRAIT as i16,
                    None => chosen.unwrap_or(DMORIENT_PORTRAIT as i16),
                };
                // SAFETY: as above; the whole block (with the driver's bytes after the public
                // part) goes to `ResetDCW`, between pages as it wants.
                let ok = unsafe {
                    (*dm).Anonymous1.Anonymous1.dmOrientation = turn;
                    (*dm).dmFields |= DM_ORIENTATION;
                    !ResetDCW(self.dc, dm).is_null()
                };
                check(ok, "ResetDC")?;
            }
            let Some((placed, t)) = self.target(w, h, &picture) else {
                log!("print: image {i}, {w} × {h}, has no place on the sheet");
                self.unreadable += 1;
                continue;
            };
            self.start()?;
            self.page(picture.pixels, &placed, &t)?;
            self.printed += 1;
        }
        Ok(())
    }

    /// Where the image goes on the sheet as the printer has it now: in points, and in its pixels.
    fn target(&self, w: u32, h: u32, picture: &Picture) -> Option<(Placed, Target)> {
        let caps = caps(self.dc);
        let sheet = sheet(&caps)?;
        let placed = place_at(w, h, natural_dpi(picture.density.as_ref()), &sheet, &picture.layout)?;
        let t = target_scaled(&placed.image, &caps, picture.layout.scaling);
        log!("print: {w} × {h} on {caps:?}: {t:?}");
        Some((placed, t))
    }

    /// The document, before the first page.
    fn start(&mut self) -> Result<(), Fault> {
        if self.id != 0 {
            return Ok(());
        }
        let name: Vec<u16> = self.name.encode_utf16().chain(Some(0)).collect();
        let di = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: name.as_ptr(), lpszOutput: null(), lpszDatatype: null(), fwType: 0 };
        // SAFETY: the device context and a DOCINFOW whose name lives until the call returns.
        // "Microsoft Print to PDF" asks here where to save the file.
        let id = unsafe { StartDocW(self.dc, &di) };
        check(id > 0, "StartDoc")?;
        self.id = id as u32;
        Ok(())
    }

    /// One sheet: the image drawn on `t` (`placed` on the sheet), cut to what goes there and
    /// reduced first to what paper shows.
    fn page(&self, pixels: image::RgbaImage, placed: &Placed, t: &Target) -> Result<(), Fault> {
        let pixels = crate::print::on_white(&crate::print::reduced(crate::print::cut(pixels, &placed.keep), &placed.image));
        let (w, h) = pixels.dimensions();
        let bits = bitmap_rows(pixels.as_raw(), w as usize);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: h as i32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: the device context; `bits` holds `h` rows of `w` pixels of 4 bytes, as `info`
        // says, alive until the call returns.
        unsafe {
            // `ResetDCW` takes the device context back to its defaults: the smooth reduction
            // (and its brush origin, which it needs) each page.
            SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, null_mut());
            check(StartPage(self.dc) > 0, "StartPage")?;
            let lines = StretchDIBits(self.dc, t.x, t.y, t.width, t.height, 0, 0, w as i32, h as i32, bits.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
            check(lines != 0 && lines != GDI_ERROR, "StretchDIBits")?;
            check(EndPage(self.dc) > 0, "EndPage")
        }
    }

    /// The end of the job: the document closed, or dropped after a step that failed. A "Save as"
    /// of "Microsoft Print to PDF" closed with Cancel fails `StartDoc` with ERROR_CANCELLED: no
    /// message, as for the print window. Nor for a print cancelled in the printer's queue, where
    /// the guide says to stop it.
    fn end(&mut self, r: Result<(), Fault>) -> Outcome {
        let r = r.and_then(|()| {
            // SAFETY: the device context, with the document started.
            if self.id != 0 { check(unsafe { EndDoc(self.dc) } > 0, "EndDoc") } else { Ok(()) }
        });
        match r {
            Ok(()) => Outcome::Printed { pages: self.printed, unreadable: self.unreadable },
            Err(f) => {
                log!("print: {} failed, error {} after {} pages", f.step, f.code, self.printed);
                // Asked before `AbortDoc`, which takes the job out of the queue too.
                let cancelled = f.code == ERROR_CANCELLED || crate::print_win_queue::cancelled(&self.printer, self.id);
                if self.id != 0 {
                    // SAFETY: the device context, with the document started and not ended.
                    unsafe { AbortDoc(self.dc) };
                }
                if cancelled {
                    Outcome::Cancelled
                } else {
                    Outcome::Failed(format!("{} ({})", std::io::Error::from_raw_os_error(f.code as i32), f.step))
                }
            }
        }
    }
}

/// The sheet of the printer's device context as it is now.
fn caps(dc: HDC) -> Caps {
    // SAFETY: a printer's device context, alive until `Handles` is dropped.
    let cap = |i: u32| unsafe { GetDeviceCaps(dc, i as i32) };
    Caps {
        paper_width: cap(PHYSICALWIDTH),
        paper_height: cap(PHYSICALHEIGHT),
        offset_x: cap(PHYSICALOFFSETX),
        offset_y: cap(PHYSICALOFFSETY),
        printable_width: cap(HORZRES),
        printable_height: cap(VERTRES),
        dpi_x: cap(LOGPIXELSX),
        dpi_y: cap(LOGPIXELSY),
    }
}

/// `Err` with Windows's last error when `ok` is false.
fn check(ok: bool, step: &'static str) -> Result<(), Fault> {
    // SAFETY: no arguments; this thread's last error, read right after the call that failed.
    if ok { Ok(()) } else { Err(Fault { step, code: unsafe { GetLastError() } }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::ERROR_INVALID_PARAMETER;
    use windows_sys::Win32::Graphics::Gdi::CreateDCW;
    use windows_sys::Win32::Graphics::Printing::{ClosePrinter, JOB_CONTROL_DELETE, OpenPrinterW, PRINTER_HANDLE, SetJobW};

    /// 13/12: cancelled in the printer's queue, halfway, the print said "Cannot print: the
    /// parameter is incorrect (EndPage)". The same error with the job still there is an error.
    #[test]
    #[ignore = "needs the printer Microsoft Print to PDF"]
    fn cancelled_in_the_queue_live() {
        let dir = std::env::temp_dir().join(format!("ecs-print-queue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let printer = w("Microsoft Print to PDF");
        for cancel in [true, false] {
            let (name, file) = (w("EyeCanSee test"), w(dir.join(format!("{cancel}.pdf")).to_str().unwrap()));
            let di = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: name.as_ptr(), lpszOutput: file.as_ptr(), lpszDatatype: null(), fwType: 0 };
            // SAFETY: texts ended by a zero that live until the calls return; the device context
            // is deleted at the end and the printer closed once.
            let outcome = unsafe {
                let dc = CreateDCW(null(), printer.as_ptr(), null(), null());
                assert!(!dc.is_null(), "no printer Microsoft Print to PDF");
                let id = StartDocW(dc, &di);
                assert!(id > 0 && StartPage(dc) > 0 && EndPage(dc) > 0);
                if cancel {
                    let mut h = PRINTER_HANDLE::default();
                    assert!(OpenPrinterW(printer.as_ptr(), &mut h, null()) != 0);
                    assert!(SetJobW(h, id as u32, 0, null(), JOB_CONTROL_DELETE) != 0);
                    ClosePrinter(h);
                }
                let mut job = Job { dc, name: "EyeCanSee test", printer: printer.clone(), id: id as u32, printed: 1, unreadable: 0 };
                let outcome = job.end(Err(Fault { step: "EndPage", code: ERROR_INVALID_PARAMETER }));
                DeleteDC(dc);
                outcome
            };
            assert_eq!(matches!(outcome, Outcome::Cancelled), cancel, "{outcome:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

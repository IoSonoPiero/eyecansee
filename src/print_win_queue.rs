//! Our job in the printer's queue (#385, feature `print`): whether somebody cancelled it there, the
//! way the guide says to stop a print on Windows. The step of GDI that then fails gives a code that
//! means anything (87, "the parameter is incorrect", with the sheets on their way, 13/12/2026), so
//! the queue is asked instead.

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, GetLastError, HGLOBAL};
use windows_sys::Win32::Graphics::Printing::{ClosePrinter, GetJobW, JOB_INFO_1W, JOB_STATUS_DELETED, JOB_STATUS_DELETING, OpenPrinterW, PRINTER_HANDLE};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Controls::Dialogs::DEVNAMES;

/// The printer's name, ended by a zero, in what the print window returned; empty with none.
pub(crate) fn printer(dev_names: HGLOBAL) -> Vec<u16> {
    // SAFETY: null or the block `PrintDlgExW` allocated, locked while it is read: a DEVNAMES
    // followed by its texts, each ended by a zero, at the offsets it gives (in characters).
    unsafe {
        let p = GlobalLock(dev_names) as *const DEVNAMES;
        if p.is_null() {
            return Vec::new();
        }
        let name = (p as *const u16).add((*p).wDeviceOffset as usize);
        let name = (0..).map(|i| *name.add(i)).take_while(|&c| c != 0).chain([0]).collect();
        GlobalUnlock(dev_names);
        name
    }
}

/// The job `id` was cancelled in the queue of `printer`: on its way out, or no longer there. False
/// when the queue cannot be asked: the step that failed is then said as an error.
pub(crate) fn cancelled(printer: &[u16], id: u32) -> bool {
    if printer.last() != Some(&0) || id == 0 {
        return false;
    }
    let mut h = PRINTER_HANDLE::default();
    // SAFETY: a name ended by a zero (above) and where the handle goes; closed below.
    if unsafe { OpenPrinterW(printer.as_ptr(), &mut h, null()) } == 0 {
        return false;
    }
    let found = status(h, id);
    // SAFETY: opened above, closed once.
    unsafe { ClosePrinter(h) };
    log!("print: job {id} in the queue: {found:?}");
    out(found)
}

/// The job's `JOB_STATUS_…`, or Windows's error.
fn status(h: PRINTER_HANDLE, id: u32) -> Result<u32, u32> {
    let mut need = 0;
    // SAFETY: the open printer, and no room on purpose: it answers how much it needs.
    let code = unsafe {
        GetJobW(h, id, 1, null_mut(), 0, &mut need);
        GetLastError()
    };
    if code != ERROR_INSUFFICIENT_BUFFER {
        return Err(code);
    }
    // In u64s, aligned as JOB_INFO_1W wants; room also for a text that grew in the meantime.
    let mut room = vec![0u64; (need as usize + 1024).max(size_of::<JOB_INFO_1W>()).div_ceil(8)];
    // SAFETY: as many bytes as said; read as a JOB_INFO_1W only once it was filled.
    unsafe {
        if GetJobW(h, id, 1, room.as_mut_ptr().cast(), (room.len() * 8) as u32, &mut need) == 0 {
            return Err(GetLastError());
        }
        Ok((*room.as_ptr().cast::<JOB_INFO_1W>()).Status)
    }
}

/// On its way out of the queue, or not there: Windows calls a job it does not have a wrong
/// parameter. Any other error says nothing of the job.
fn out(found: Result<u32, u32>) -> bool {
    match found {
        Ok(status) => status & (JOB_STATUS_DELETING | JOB_STATUS_DELETED) != 0,
        Err(code) => code == ERROR_INVALID_PARAMETER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GlobalFree};
    use windows_sys::Win32::Graphics::Printing::{JOB_STATUS_ERROR, JOB_STATUS_PRINTING, JOB_STATUS_SPOOLING};
    use windows_sys::Win32::System::Memory::{GHND, GlobalAlloc};

    /// 13/12: the queue says "Deleting, Spooling" while the sheets still go, then nothing.
    #[test]
    fn cancelled_is_on_its_way_out_or_gone() {
        assert!(out(Ok(JOB_STATUS_DELETING | JOB_STATUS_SPOOLING)));
        assert!(out(Ok(JOB_STATUS_DELETED)));
        assert!(out(Err(ERROR_INVALID_PARAMETER)), "no longer there");
        assert!(!out(Ok(JOB_STATUS_SPOOLING | JOB_STATUS_PRINTING)), "under way");
        assert!(!out(Ok(JOB_STATUS_ERROR | JOB_STATUS_PRINTING)), "a printer in trouble is an error, not a cancel");
        assert!(!out(Err(ERROR_ACCESS_DENIED)), "not known");
    }

    #[test]
    fn the_printer_s_name_in_the_window_s_answer() {
        assert!(printer(null_mut()).is_empty());
        let texts: Vec<u16> = "winspool\0Made-up printer\0port:\0".encode_utf16().collect();
        // SAFETY: a block of our own, large enough, written whole and then freed.
        let name = unsafe {
            let h = GlobalAlloc(GHND, 8 + texts.len() * 2);
            let p = GlobalLock(h) as *mut u16;
            *(p as *mut DEVNAMES) = DEVNAMES { wDriverOffset: 4, wDeviceOffset: 4 + 9, wOutputOffset: 4 + 9 + 16, wDefault: 0 };
            std::ptr::copy_nonoverlapping(texts.as_ptr(), p.add(4), texts.len());
            GlobalUnlock(h);
            let name = printer(h);
            GlobalFree(h);
            name
        };
        assert_eq!(String::from_utf16(&name).unwrap(), "Made-up printer\0");
    }

    #[test]
    fn no_printer_no_answer() {
        assert!(!cancelled(&[], 1));
        assert!(!cancelled(&"EyeCanSee made-up printer that is not there\0".encode_utf16().collect::<Vec<_>>(), 1));
    }
}

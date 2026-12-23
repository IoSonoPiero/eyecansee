//! The drag of the system on Windows (#382), through the shell: the items as `CF_HDROP` in the
//! shell's own data object (`SHCreateDataObject`, which also keeps what the drag image needs),
//! the Windows thumbnail of the first item beside the pointer (`IShellItemImageFactory` and
//! `IDragSourceHelper`, as File Explorer), and `SHDoDragDrop` with the shell's drop source (Esc
//! cancels, letting go drops), a copy only. `SHDoDragDrop` runs its own loop on the thread of the
//! window, inside the frame: the window stays still until the drop (winit #4856; small test of
//! 2/12, `DoDragDrop` with `CF_HDROP` to File Explorer and the desktop).
//!
//! Brought back over the window the drag stays the system's: winit's drop target takes it, and
//! EyeCanSee does nothing with files dropped from outside.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, GlobalFree, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW, HBITMAP, HGDIOBJ};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IBindCtx, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT_COPY, IDropSource, OleInitialize};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, IShellItemImageFactory, SHCreateDataObject, SHCreateItemFromParsingName, SHDRAGIMAGE, SHDoDragDrop, SIIGBF_ICONONLY, SIIGBF_INCACHEONLY, SIIGBF_RESIZETOFIT};
use windows::core::{HSTRING, IUnknown};

/// `bind` ran.
static BOUND: AtomicBool = AtomicBool::new(false);
/// OLE is ready on the thread of the window.
static READY: AtomicBool = AtomicBool::new(false);
/// `SHDoDragDrop` returned: the drag handed over is over (`Back::Ended`).
static ENDED: AtomicBool = AtomicBool::new(false);

/// Side of the thumbnail beside the pointer, in pixels: File Explorer's large icons.
const THUMB: i32 = 96;

/// Once, on the thread of the window: OLE, which winit has already started there for its drop
/// target (a second call only counts up). Without it nothing goes out of the window.
pub(super) fn bind() {
    if BOUND.swap(true, Ordering::SeqCst) {
        return;
    }
    // SAFETY: no reserved pointer; on the thread of the window, where `SHDoDragDrop` runs.
    match unsafe { OleInitialize(None) } {
        Ok(()) => READY.store(true, Ordering::SeqCst),
        Err(e) => log!("drag out: OLE not ready on the window's thread ({e}); nothing goes out of the window"),
    }
}

pub(super) fn ready() -> bool {
    READY.load(Ordering::SeqCst)
}

pub(super) fn take_ended() -> bool {
    ENDED.swap(false, Ordering::SeqCst)
}

/// The drag of the system, until the drop or Esc.
pub(super) fn start(files: &[PathBuf]) -> Result<(), String> {
    let paths: Vec<String> = files.iter().map(|f| super::hdrop_path(&f.to_string_lossy())).collect();
    let Some(first) = paths.first() else { return Err("no items".into()) };
    let data = data_object(&paths).map_err(|e| format!("the data object for the system: {e}"))?;
    if let Err(e) = thumbnail(first, &data) {
        log!("drag out: no thumbnail beside the pointer ({e})");
    }
    // SAFETY: on the thread of the window, OLE ready; the data object lives until it returns.
    let done = unsafe { SHDoDragDrop(None, &data, None::<&IDropSource>, DROPEFFECT_COPY) };
    match done {
        Ok(effect) => {
            log!("drag out: the system's drag is over, effect {:#x} (0 cancelled or refused, 1 copied)", effect.0);
            ENDED.store(true, Ordering::SeqCst);
            Ok(())
        }
        Err(e) => Err(format!("SHDoDragDrop: {e}")),
    }
}

/// The shell's data object, with `paths` as `CF_HDROP` (it keeps any format given with `SetData`,
/// as the drag image helper needs).
fn data_object(paths: &[String]) -> windows::core::Result<IDataObject> {
    let bytes = super::hdrop_bytes(paths);
    // SAFETY: an empty data object of the shell; the block is `bytes.len()` long, locked while
    // written, and the data object's after `SetData` with release (freed here if refused).
    unsafe {
        let data: IDataObject = SHCreateDataObject(None, None, None::<&IDataObject>)?;
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            let e = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        if let Err(e) = data.SetData(&format, &medium, true) {
            let _ = GlobalFree(Some(h));
            return Err(e);
        }
        Ok(data)
    }
}

/// Beside the pointer, the thumbnail Windows shows for `path` (a folder's icon for a folder), only
/// if Windows has it already; otherwise the icon of its type. Never made now: that reads the file,
/// which on a slow network folder held the window and the drag for seconds (audit 8/12 F8.2).
fn thumbnail(path: &str, data: &IDataObject) -> windows::core::Result<()> {
    // SAFETY: COM calls on the thread of the window; the bitmap is the helper's once it takes it,
    // freed here otherwise; its pixels are read and written within its own size.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>)?;
        let size = SIZE { cx: THUMB, cy: THUMB };
        let bitmap = item.GetImage(size, SIIGBF_RESIZETOFIT | SIIGBF_INCACHEONLY).or_else(|_| item.GetImage(size, SIIGBF_ICONONLY))?;
        let (w, h) = visible(bitmap);
        let image = SHDRAGIMAGE { sizeDragImage: SIZE { cx: w, cy: h }, ptOffset: POINT { x: w / 2, y: h * 3 / 4 }, hbmpDragImage: bitmap, crColorKey: COLORREF(u32::MAX) };
        let helper: windows::core::Result<IDragSourceHelper> = CoCreateInstance(&CLSID_DragDropHelper, None::<&IUnknown>, CLSCTX_INPROC_SERVER);
        if let Err(e) = helper.and_then(|helper| helper.InitializeFromBitmap(&image, data)) {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return Err(e);
        }
    }
    Ok(())
}

/// The size of `bitmap`; its pixels made opaque when they say nothing of transparency (photo
/// thumbnails may come with every alpha at 0, which would show nothing).
///
/// # Safety
/// `bitmap` is a live bitmap of this process.
unsafe fn visible(bitmap: HBITMAP) -> (i32, i32) {
    let mut info = BITMAP::default();
    // SAFETY: `info` is a BITMAP on the stack, of the size given.
    let got = unsafe { GetObjectW(HGDIOBJ(bitmap.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut BITMAP as *mut core::ffi::c_void)) };
    if got == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
        return (THUMB, THUMB);
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    if info.bmBitsPixel == 32 && !info.bmBits.is_null() && info.bmWidthBytes > 0 {
        let len = info.bmWidthBytes as usize * h as usize;
        // SAFETY: a DIB section's pixels, `bmWidthBytes` a row for `bmHeight` rows.
        let pixels = unsafe { std::slice::from_raw_parts_mut(info.bmBits as *mut u8, len) };
        super::opaque_without_alpha(pixels);
    }
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{folder_of_length, guard, own_folder_phases, phase};
    use windows::Win32::System::Ole::ReleaseStgMedium;
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP, IShellItem};

    /// D231: a file dragged out of the window, its path past the 260 characters of Windows' old
    /// limit: what another program gets from the data object of the drag (`DragQueryFileW`), and
    /// whether it opens it: with Rust's std (which adds `\\?\` itself), with a call of Windows on
    /// the path as it is, and through the shell, as File Explorer. No mouse, no drop. Printed; it
    /// fails only if the path handed over is not that of the file.
    #[test]
    #[ignore = "a check on Windows, whose paths had a limit of 260 characters (D231)"]
    fn drag_out_past_260_characters_live() {
        if own_folder_phases("drag_out::ole::tests::drag_out_past_260_characters_live", &[], &["short", "long"]) {
            return;
        }
        let phase = phase();
        // A made-up file.
        let dir = folder_of_length(&guard().join("d"), if phase == "short" { 200 } else { 320 });
        let file = dir.join("made-up.jpg");
        std::fs::write(&file, b"made up").unwrap();
        // As `Store::local_file` gives it, with `\\?\`.
        let given = super::super::hdrop_path(&file.canonicalize().unwrap().to_string_lossy());

        // SAFETY: COM on this thread for the whole test; the medium is the data object's copy,
        // released after the last read of its path.
        let (got, thumb) = unsafe {
            OleInitialize(None).unwrap();
            let data = data_object(std::slice::from_ref(&given)).unwrap();
            let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let mut medium = data.GetData(&format).unwrap();
            let drop = HDROP(medium.u.hGlobal.0);
            let mut wide = vec![0u16; DragQueryFileW(drop, 0, None) as usize + 1];
            let n = DragQueryFileW(drop, 0, Some(&mut wide[..])) as usize;
            ReleaseStgMedium(&mut medium);
            (String::from_utf16_lossy(&wide[..n]), thumbnail(&given, &data))
        };
        let by_std = std::fs::read(&got).map(|b| b == b"made up");
        let wide: Vec<u16> = got.encode_utf16().chain([0]).collect();
        // SAFETY: a path ending in a zero, alive for the call.
        let plain = match unsafe { windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(wide.as_ptr()) } {
            u32::MAX => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        };
        // SAFETY: COM is ready on this thread.
        let shell = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(got.as_str()), None::<&IBindCtx>) }.map(|_| ());
        println!("\nD231: drag {phase}: {} characters, handed over {}, with \\\\?\\ {}; std::fs {by_std:?}; Windows on the path as it is {plain:?}; the shell {shell:?}; thumbnail {thumb:?}", got.encode_utf16().count(), if got == given { "whole" } else { "CHANGED" }, got.starts_with(r"\\?\"));
        assert_eq!(got, given, "another path handed over");
    }
}

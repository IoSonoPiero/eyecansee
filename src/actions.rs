//! Menu items and keys that act on the whole app: what each item of the menu bar and of the
//! right-click menus does, F2, F5 and Delete (F1 in `frame.rs`), thumbnails made again.

use eframe::egui::{self, Key};

use crate::address::AddressForm;
use crate::loader::Msg;
use crate::navigation::Go;
use crate::{App, browser, meta, settings, thumbcache, transform, update};

/// Items of the menu bar and of the right-click menus: the menus only record the choice, which
/// runs afterwards (`App::run`) with access to the whole app.
#[derive(Debug, Clone)]
pub(crate) enum Act {
    /// A submenu of a right-click menu (Transform): never run itself.
    Submenu(Vec<browser::MenuItem>),
    /// A right-click item shown greyed out, with why on hover: never run.
    Off(String),
    Address,
    Servers,
    /// A bookmark opened, by its place in the list.
    Bookmark(usize),
    /// "+ Add current folder" (in the viewer, the image), or a folder of a right-click menu.
    AddBookmark(Option<String>),
    /// The lit star, or a folder of a right-click menu that is a bookmark already.
    RemoveBookmark(Option<String>),
    /// A bookmark removed by its place in the list: the right-click menu of the left panel (#351).
    RemoveBookmarkAt(usize),
    /// Bookmarks > Configure….
    Bookmarks,
    Options,
    /// Tools > Create desktop icon (Windows, #210).
    DesktopIcon,
    /// Ctrl+A in the grid.
    SelectAll,
    /// The right-click menu of a PDF in the viewer (#425): Copy the text, Select all the text.
    #[cfg(feature = "pdf")]
    #[allow(dead_code, reason = "in the menu once selecting the text works (#425)")]
    PdfCopyText,
    #[cfg(feature = "pdf")]
    #[allow(dead_code, reason = "in the menu once selecting the text works (#425)")]
    PdfSelectAll,
    /// Edit > Undo, Ctrl+Z in the grid: the last move or copy of files (#377).
    UndoFiles,
    /// Save as… of Rotate and crop, from the message saying it cannot save over the original.
    RotateSaveAs,
    /// Item (`None` = the selected one or the one in the viewer); `true`: for good (Shift+Del).
    Delete(Option<String>, bool),
    Rename(Option<String>),
    /// File > New window: another EyeCanSee window on the folder open (#130).
    NewWindow,
    /// File > New image…: the window of its size and background.
    NewImage,
    /// File > Open from clipboard: an image copied in another program, in the editor.
    OpenClipboard,
    /// A new folder: in that folder, or in the folder open (`None`).
    NewFolder(Option<String>),
    /// "Save in another format" for an image (`None` = the selected one or the one in the viewer).
    Convert(Option<String>),
    /// Export as a 3D model…: the window that saves the 3D models chosen in another 3D format,
    /// next to them (`None` = the marked ones, the selected one or the one in the viewer).
    ExportModel(Option<String>),
    /// Extract pages… or Remove pages… of a TIFF (#439), its window (`None` = the selected one or the
    /// one in the viewer).
    Pages(crate::pages_jobs::Op, Option<String>),
    /// Convert…: the window of Convert and resize on the pictures and videos of the grid, on the
    /// part of the format (`None` = the marked ones or the selected one).
    Batch(Option<String>),
    /// Resize > a preset: the pictures of the grid resized at once, next to them (same `None`).
    Resize(crate::batch::Size, Option<String>),
    /// Resize > Custom…: the same window on the pictures, on the part of the size, in their own
    /// format (same `None`).
    ResizeCustom(Option<String>),
    /// CAD drawings of the grid, or the one in the viewer, as pictures or SVG, drawn again (same `None`).
    ExportDrawings(Option<String>),
    /// Copy with the metadata…: the window of Convert… preset on copied streams, the video
    /// rewritten with its metadata (same `None`).
    CopyMeta(Option<String>),
    /// The window of Convert… on the audio only: taken out of the videos, or extracted (same `None`).
    Audio(crate::audio_job::AudioJob, Option<String>),
    /// Encrypt with a password… and Decrypt… (#19), their windows (same `None`).
    Encrypt(Option<String>),
    Decrypt(Option<String>),
    /// Recognize text…: the OCR's window on a PDF or a picture (#507, same `None`).
    #[cfg(feature = "pdf")]
    Ocr(Option<String>),
    /// Copy the text of a picture, or of an area of it (`true`), by the OCR (same `None`).
    CopyText(Option<String>, bool),
    /// Copy the text in other languages…: the window with the languages first (same `None`).
    CopyTextOther(Option<String>),
    /// Slideshow of the marked images, or of the folder from this one (`None` = the selected one
    /// or the one in the viewer).
    Slideshow(Option<String>),
    /// Find duplicates in a folder (`None` = the one open).
    Duplicates(Option<String>),
    /// Makes the thumbnails again (`None` = the selected images or the one in the viewer).
    RedoThumbs(Option<String>),
    /// Shift+F5: every thumbnail of the open folder made again, and the folder read again.
    RedoAllThumbs,
    /// A flip or quarter turn: in the viewer shown until saved; in the grid the item (`None` = the
    /// selected or marked images) saved straight away, after a confirmation.
    Transform(transform::Op, Option<String>),
    /// Rotate by any angle and crop, one image (`None` = the selected one or the one in the viewer).
    RotateCrop(Option<String>),
    /// Edit image…: the editor on one image (`None` = the selected one or the one in the viewer).
    Edit(Option<String>),
    /// The pages of the PDF chosen, to turn, move and take out (`pdf_pages`).
    #[cfg(feature = "pdf")]
    PdfPages(Option<String>),
    /// The editor's result to the clipboard (Copy there); with Selection, that part.
    EditCopy,
    /// Ctrl+C in the editor: the object selected kept for Ctrl+V (`edit::dup`); else as `EditCopy`.
    EditCopyKey,
    /// Selection: the part copied, then covered with the background colour.
    EditCut,
    /// The part copied, as a patch; or an image from the clipboard of another program.
    EditPaste(Option<std::sync::Arc<eframe::egui::ColorImage>>),
    /// The turned image saved over the original (after a confirmation).
    Save,
    /// File > Print…, Ctrl + P (#385): the image in the viewer, or the images chosen in the grid.
    #[cfg(feature = "print")]
    Print,
    /// Puts back from the trash an item, or everything if it is a trash folder (`None` = selected).
    Restore(Option<String>),
    Copy(Option<String>),
    /// The viewer's image (a video's frame) to the system clipboard, for another program (#430).
    CopyImage,
    Cut(Option<String>),
    /// Into a folder (`None` = the one open), from a menu or the toolbar: first the clipboard is
    /// read (`App::ask_paste`), then it is a Ctrl+V.
    Paste(Option<String>),
    /// Ctrl+V, with the clipboard still holding the copy: into a folder (`None` = the one open).
    PasteNow(Option<String>),
    /// "Take this file out of the copy": only this item, even with others selected (#384).
    TakeOut(String),
    /// The selected items with the mark of the copy out of it (`None`: as `App::chosen`, #384).
    TakeOutChosen(Option<String>),
    /// Everything out of the copy: the ✕ of the status bar, Esc in the grid, the Edit menu (#384).
    TakeOutAll,
    Quit,
    /// Install the downloaded update and start EyeCanSee again.
    Update,
    /// The selected grid item.
    Open,
    /// A folder of the tree.
    OpenDir(String),
    Back,
    Refresh,
    Go(Go),
    /// The View menu's first and last page of the PDF open, as Home and End on it (PDF35).
    #[cfg(feature = "pdf")]
    Page(crate::pdf_column::Move),
    /// View > Page thumbnails (F9): the strip of a PDF's page thumbnails shown and hidden (PDF36).
    #[cfg(feature = "pdf")]
    PdfStrip,
    Up,
    Manual,
    CheckUpdates,
    About,
    Meta(meta::Group),
    /// The ℹ button: all the metadata boxes closed, or all opened.
    MetaAll,
    Sort(settings::SortBy),
    SortDesc,
    /// The title of a column in the details view: that order, or its other direction (#449).
    SortColumn(settings::SortBy),
    /// The title Resolution of the details view (`pixel_order`).
    SortPixels,
    /// View > Grid and Details, their button, Ctrl + 1 and Ctrl + 2 (#449).
    View(crate::grid_list::View),
    Show(settings::Show),
    /// View > Filter… (Ctrl+I, #350).
    Filter,
    /// View > Layers (Ctrl+L): the layers panel of a CAD drawing, open and closed.
    Layers,
    /// View > Measure (M): the Measure tool on a drawing or a model, on and off.
    Measure,
    /// Compare drawings: the two CAD drawings chosen in the grid, one over the other (#143).
    Compare,
    /// View > Full screen and the viewer's right-click menu (#358): what F11 does.
    FullScreen,
}

/// Image > Transform, as GIMP orders it: flips, then turns. Label and keys (Fluent ids).
pub(crate) fn transform_items() -> [(transform::Op, &'static str, Option<&'static str>); 5] {
    use transform::Op::*;
    [
        (FlipH, "tf-flip-h", None),
        (FlipV, "tf-flip-v", None),
        (Cw, "tf-rotate-cw", Some("key-rotate-cw")),
        (Ccw, "tf-rotate-ccw", Some("key-rotate-ccw")),
        (Half, "tf-rotate-180", None),
    ]
}

impl Act {
    /// The icon of its menu items (and of its toolbar button): the same everywhere.
    pub(crate) fn icon(&self) -> Option<crate::icons::Line> {
        use crate::icons::Line;
        use transform::Op;
        Some(match self {
            Act::Address => Line::Address,
            Act::Servers => Line::Server,
            Act::Options => Line::Settings,
            Act::Delete(..) => Line::Delete,
            Act::Rename(_) => Line::Rename,
            Act::NewFolder(_) => Line::NewFolder,
            Act::NewImage => Line::NewImage,
            Act::OpenClipboard => Line::Paste,
            Act::Convert(_) | Act::ExportModel(..) | Act::ExportDrawings(_) => Line::SaveAs,
            Act::Batch(_) => Line::Batch,
            Act::Duplicates(_) => Line::Duplicates,
            Act::AddBookmark(_) => Line::Star,
            Act::RemoveBookmark(_) | Act::RemoveBookmarkAt(_) => Line::StarFilled,
            Act::Slideshow(_) => Line::Slideshow,
            Act::RedoThumbs(_) | Act::RedoAllThumbs | Act::Refresh => Line::Refresh,
            Act::Transform(Op::Cw, _) => Line::RotateCw,
            Act::Transform(Op::Ccw, _) => Line::RotateCcw,
            Act::Transform(Op::FlipH, _) => Line::FlipH,
            Act::Transform(Op::FlipV, _) => Line::FlipV,
            Act::RotateCrop(_) => Line::Crop,
            Act::Edit(_) => Line::Edit,
            #[cfg(feature = "pdf")]
            Act::PdfPages(_) => Line::Edit,
            Act::EditCopy | Act::EditCopyKey | Act::Copy(_) | Act::CopyImage | Act::CopyText(..) | Act::CopyTextOther(_) => Line::Copy,
            #[cfg(feature = "pdf")]
            Act::PdfCopyText => Line::Copy,
            Act::EditCut => Line::Cut,
            Act::EditPaste(_) => Line::Paste,
            Act::Save => Line::Save,
            Act::Restore(_) | Act::UndoFiles => Line::Undo,
            Act::Cut(_) => Line::Cut,
            Act::Paste(_) => Line::Paste,
            Act::TakeOut(_) | Act::TakeOutChosen(_) | Act::TakeOutAll => Line::Close,
            Act::Quit => Line::Quit,
            Act::Back | Act::View(crate::grid_list::View::Grid) => Line::Grid,
            Act::View(crate::grid_list::View::Details) => Line::List,
            Act::Up => Line::Up,
            Act::Manual => Line::Manual,
            Act::CheckUpdates | Act::Update => Line::Updates,
            Act::About | Act::MetaAll => Line::Info,
            _ => return None,
        })
    }

    /// What it works on, said on hover where it could be taken for another (`browser::with_about`).
    pub(crate) fn about(&self) -> Option<&'static str> {
        match self {
            Act::Convert(_) => Some("menu-save-copy-about"),
            Act::Batch(_) => Some("menu-batch-about"),
            #[cfg(feature = "print")]
            Act::Print => Some(crate::print::text::ABOUT),
            _ => None,
        }
    }
}

/// The texts `Act::about` names, translated, for the menus drawn this frame.
#[cfg(not(feature = "print"))]
pub(crate) const ABOUT: &[&str] = &["menu-save-copy-about", "menu-batch-about"];
#[cfg(feature = "print")]
pub(crate) const ABOUT: &[&str] = &["menu-save-copy-about", "menu-batch-about", crate::print::text::ABOUT];

impl App {
    pub(crate) fn global_keys(&mut self, ctx: &egui::Context) {
        // F5 and Delete with Shift or without, as it was at their press; the first one of a slow
        // frame, as the window that asks about it would have taken the next.
        let shift = |i: &egui::InputState, key| crate::viewer::presses(i, key).next().map(|m| m.shift);
        let (refresh, delete, rename) = ctx.input(|i| (shift(i, Key::F5), shift(i, Key::Delete), i.key_pressed(Key::F2)));
        // Ctrl+Shift+N, as in the file managers.
        let new_folder = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::N));
        // Nothing into the folder, nor on its items, while the grid turns over it (`list_hidden`).
        let hidden = self.list_hidden();
        if new_folder && !ctx.egui_wants_keyboard_input() && !hidden {
            self.ask_new_folder(None);
        }
        // Ctrl+N: a new image (after Ctrl+Shift+N, which took the key for a folder), as the menu.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::N)) && !ctx.egui_wants_keyboard_input() && self.can_new_image() {
            self.new_image = Some(crate::new_image::Form::new());
        }
        // Ctrl+E, as Photos on Windows: Edit image, and Edit pages on a PDF, or in the status bar why
        // not. `chosen_now`: in the grid of a trash its PDFs too, which `files_chosen_now` leaves out.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::E)) && !ctx.egui_wants_keyboard_input() {
            match self.edit_entry(None) {
                (_, act, _) if self.told_waits(ctx, &act) => {}
                #[cfg(feature = "pdf")]
                (_, act @ Act::PdfPages(_), None) => self.run(ctx, act),
                #[cfg(feature = "pdf")]
                (_, _, Some(why)) if self.pdf_pages_offered(&self.chosen_now()) => self.pdf_note(ctx, why, crate::watch::NOTE_SECS),
                (_, Act::Edit(_), _) if self.can_edit(None) && !self.chosen_in_trash() => self.open_editor(None, crate::edit_page::Tool::Select),
                _ => {}
            }
        }
        // Ctrl+P: File > Print… (#385).
        #[cfg(feature = "print")]
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::P)) && !ctx.egui_wants_keyboard_input() && !hidden {
            self.run(ctx, Act::Print);
        }
        self.bookmark_keys(ctx);
        self.turn_keys(ctx);
        // Ctrl+Shift+S in the grid (Piero, 24/12): File > Save as…, where it is on (`save_as_off`). The
        // viewer, the pages and the editor take it themselves. Ctrl+S alone is left as it is.
        let save_as = self.viewing.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::S));
        // Ctrl+B and Ctrl+D: Convert…, Find duplicates (as their toolbar buttons).
        let (batch, duplicates) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::COMMAND, Key::B), i.consume_key(egui::Modifiers::COMMAND, Key::D)));
        if !ctx.egui_wants_keyboard_input() {
            if save_as && self.save_as_off().is_none() {
                self.act = Some(Act::Convert(None));
            }
            if batch && self.batch_off().is_none() {
                self.act = Some(Act::Batch(None));
            }
            if duplicates && self.duplicates_off().is_none() {
                self.act = Some(Act::Duplicates(None));
            }
        }
        if !ctx.egui_wants_keyboard_input() && self.rename.is_none() && self.new_folder.is_none() {
            if let Some(for_good) = delete {
                self.run(ctx, Act::Delete(None, for_good));
            }
            if rename {
                self.run(ctx, Act::Rename(None));
            }
        }
        // Full screen in and out. Also smoother on a monitor of the other graphics card of a hybrid
        // laptop: the desktop sends the window to it without composing (measured 2026-11-01).
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.full_screen_act(ctx);
        }
        // In the viewer as F5, where the menu's item is greyed out (#343).
        if refresh == Some(true) && self.viewing.is_none() {
            if !hidden {
                self.redo_all_thumbs(ctx);
            }
        } else if refresh.is_some() {
            self.refresh();
        }
    }

    /// Ctrl+R and Ctrl+Shift+R, in the grid and the viewer: what the Image menu's turns do, where
    /// they are on (`turns_fit`). The editor turns its own image (`edit_page.rs`).
    fn turn_keys(&mut self, ctx: &egui::Context) {
        let (ccw, cw) = ctx.input_mut(|i| {
            // With Shift first: Ctrl+R would match Ctrl+Shift+R too.
            let ccw = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::R);
            (ccw, i.consume_key(egui::Modifiers::COMMAND, Key::R))
        });
        let op = if ccw { transform::Op::Ccw } else { transform::Op::Cw };
        if (cw || ccw) && !ctx.egui_wants_keyboard_input() && self.turn_fits(op).is_some() {
            self.act = Some(Act::Transform(op, None));
        }
    }

    /// Thumbnails gone from the disk cache, then from memory (`Msg::Forgotten`): the grid asks for
    /// them again and they are made from the file (a wrong one stays otherwise, since size and
    /// date do not change).
    pub(crate) fn redo_thumbs(&mut self, ctx: &egui::Context, paths: Vec<String>) {
        let (tx, ctx, back) = (self.tx.clone(), ctx.clone(), paths.clone());
        thumbcache::forget(&self.base, paths, move || {
            let _ = tx.send(Msg::Forgotten(back));
            ctx.request_repaint();
        });
    }

    pub(crate) fn redo_all_thumbs(&mut self, ctx: &egui::Context) {
        let Some(Ok(l)) = self.listings.get(&self.dir) else { return };
        self.redo_thumbs(ctx, l.files.iter().map(|f| f.path.clone()).collect());
        self.refresh();
    }

    /// A flip or a turn: shown in the viewer until saved, saved straight away in the grid.
    fn transform(&mut self, ctx: &egui::Context, op: crate::transform::Op, path: Option<String>) {
        if self.viewing.is_some() {
            // Also from the keys: only pictures turn, not in a trash (`turns_fit`).
            if self.turn_fits(op).is_some() {
                self.turn_keeps_to_its_file();
                // Being written, also gone back to: the turn would go with the file written.
                if self.target().is_some_and(|p| self.told_being_saved(&p)) {
                    return;
                }
                let before = self.turn;
                self.turn = self.turn.then(op);
                if let Some(path) = self.target() {
                    self.turn_steps.done(&path, before, self.turn);
                }
            }
        } else {
            let paths = self.grid_turned(path, op);
            // Videos among them are saved by FFmpeg: without one, offered first (#169).
            if paths.iter().any(|p| crate::decode::is_video(p)) && self.ffmpeg_missing(crate::ffmpeg_ask::Then::Turn(paths.clone(), op)) {
                return;
            }
            if !paths.is_empty() {
                self.ask_batch_turn(ctx, paths, op);
            }
        }
    }

    /// Runs an item chosen from the menu bar or from a right-click menu.
    pub(crate) fn run(&mut self, ctx: &egui::Context, act: Act) {
        log!("menu {act:?}");
        if !self.told_waits(ctx, &act) {
            self.run_now(ctx, act);
        }
    }

    fn run_now(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Address => self.open_address = Some(AddressForm::new()),
            Act::Servers => _ = self.open_server_manager(None, |_| {}),
            Act::Options => self.open_options(),
            Act::DesktopIcon => self.desktop_icon(),
            Act::Bookmark(_) | Act::AddBookmark(_) | Act::RemoveBookmark(_) | Act::RemoveBookmarkAt(_) | Act::Bookmarks => self.bookmark_act(ctx, act),
            Act::SelectAll => self.select_all(),
            Act::RotateSaveAs => self.editor.iter_mut().for_each(|w| w.save_as = true),
            Act::Delete(path, permanent) => self.ask_delete(path, permanent),
            Act::Rename(path) => self.ask_rename(path),
            Act::NewFolder(dir) => self.ask_new_folder(dir),
            Act::NewWindow => self.new_window(ctx),
            Act::NewImage => self.new_image = Some(crate::new_image::Form::new()),
            Act::OpenClipboard => self.open_clipboard(ctx),
            Act::Convert(path) => self.open_convert(self.save_as_target(path)),
            Act::ExportModel(path) => self.open_model_export(path),
            Act::Pages(op, path) => self.open_pages(op, path),
            Act::Duplicates(dir) => self.open_duplicates(dir),
            Act::Batch(path) => self.open_batch(path),
            Act::Resize(size, path) => self.resize_now(ctx, size, path),
            Act::ResizeCustom(path) => self.open_resize(path),
            Act::ExportDrawings(path) => self.open_drawings(path),
            Act::CopyMeta(path) => self.open_copy_meta(path),
            Act::Audio(job, path) => self.open_audio(job, path),
            Act::Encrypt(path) => self.open_encrypt(path),
            Act::Decrypt(path) => self.open_decrypt(path),
            #[cfg(feature = "pdf")]
            Act::Ocr(path) => self.open_ocr(path),
            Act::CopyText(path, area) => self.copy_text(ctx, path, area),
            Act::CopyTextOther(path) => self.copy_text_other(path),
            Act::Slideshow(path) => self.start_show(ctx, path),
            Act::RedoThumbs(path) => self.redo_thumbs(ctx, self.chosen(path)),
            Act::RedoAllThumbs => self.redo_all_thumbs(ctx),
            Act::Transform(op, path) => self.transform(ctx, op, path),
            Act::RotateCrop(path) => self.open_editor(path, crate::edit_page::Tool::Crop),
            Act::Edit(path) => self.open_editor(path, crate::edit_page::Tool::Select),
            Act::EditCopy => self.edit_copy(ctx),
            Act::EditCopyKey => self.edit_copy_key(ctx),
            Act::EditCut => self.edit_cut(ctx),
            Act::EditPaste(img) => self.edit_paste(ctx, img),
            Act::Save => self.ask_save(),
            #[cfg(feature = "print")]
            Act::Print => self.ask_print(ctx),
            Act::Submenu(_) | Act::Off(_) => {}
            Act::Restore(path) => self.ask_restore(path),
            Act::UndoFiles => self.undo_files(ctx),
            Act::Copy(path) => self.clip(ctx, path, false),
            Act::CopyImage => self.copy_image(ctx),
            #[cfg(feature = "pdf")]
            Act::PdfCopyText => self.pdf_copy_text(ctx),
            Act::Cut(path) => self.clip(ctx, path, true),
            Act::Paste(dir) => self.ask_paste(ctx, dir),
            Act::PasteNow(dir) => self.paste(dir),
            Act::TakeOut(path) => self.take_out(ctx, &[path]),
            Act::TakeOutChosen(path) => self.take_out_chosen(ctx, path),
            Act::TakeOutAll => self.take_out_all(ctx),
            // "menu Quit" in the log, above.
            Act::Quit => self.quit(ctx),
            Act::Update => self.install_update(ctx),
            Act::Open => self.open_selected(),
            Act::OpenDir(dir) => self.set_dir(dir),
            Act::Back => self.close_viewer(),
            Act::Refresh => self.refresh(),
            Act::Go(to) => self.go(to),
            #[cfg(feature = "pdf")]
            Act::Page(_) | Act::PdfStrip | Act::PdfPages(_) | Act::PdfSelectAll => self.pdf_act(ctx, act),
            Act::Up => self.go_up(),
            Act::Manual => self.open_help("index"),
            Act::About => self.about = true,
            Act::CheckUpdates => self.check_updates_now(ctx),
            Act::Meta(g) => self.show_meta(g, !self.meta_shown(g)),
            Act::MetaAll => self.toggle_all_meta(),
            Act::Sort(_) | Act::SortDesc | Act::SortColumn(_) | Act::SortPixels | Act::Show(_) | Act::View(_) => self.arrange(act),
            Act::Filter => self.open_filter(),
            Act::Layers => self.layers_clicked(),
            Act::Measure => self.toggle_measure(),
            Act::Compare => self.start_compare(),
            Act::FullScreen => self.full_screen_act(ctx),
        }
    }

    /// How the grid shows a folder: the order, the kinds of files, thumbnails or rows.
    fn arrange(&mut self, act: Act) {
        match act {
            Act::Sort(by) => self.set_sort(by, self.settings.sort_desc),
            Act::SortDesc => self.set_sort(self.settings.sort_by, !self.settings.sort_desc),
            Act::SortColumn(by) => self.sort_column(by),
            Act::SortPixels => self.sort_by_pixels(),
            Act::Show(show) => self.set_show(show),
            Act::View(view) => self.set_view(view),
            _ => {}
        }
    }

    /// F11 and the Full screen entry (#358): not during the slideshow, which has its own.
    pub(crate) fn full_screen_act(&self, ctx: &egui::Context) {
        if self.show.is_none() {
            crate::viewer::toggle_full(ctx);
        }
    }

    /// The red button: the new version installed and EyeCanSee started again, or, for the copy from
    /// the Microsoft Store, the Store's page opened.
    fn install_update(&mut self, ctx: &egui::Context) {
        let Some(ready) = &self.update else { return };
        // It replaces the files the other windows run from (#130).
        if !ready.in_store() && !crate::other_windows::alone() {
            self.error = Some(self.i18n.t("update-close-others"));
            return;
        }
        #[cfg(windows)]
        let r = if ready.in_store() { update::open_store().map(|()| false) } else { update::check_file(ready).map(|()| true) };
        #[cfg(not(windows))]
        let r = update::check_file(ready).map(|()| true);
        self.update_started(ctx, r);
    }

    /// After the red button: `Ok(true)`, the file is good, and EyeCanSee closes from any page
    /// (`quit`: over the viewer the close went back to the grid, and the update waited, CQ2); the
    /// helper that installs the new version starts with that close (`update::at_close`), whose error
    /// comes here too. `Ok(false)`, the Store's page opened.
    pub(crate) fn update_started(&mut self, ctx: &egui::Context, r: Result<bool, String>) {
        match r {
            Ok(true) => self.close_then(ctx, update::at_close::Then::Update),
            Ok(false) => {}
            Err(e) => {
                log!("update: ERROR {e}");
                self.error = Some(self.i18n.t_args("update-failed", &[("detail", &update::error_detail(&self.i18n, &e))]));
                // Refused and removed (changed since it arrived): no button for a file that is
                // gone, and the update looked for again, to be downloaded anew (S8 of 28/11).
                if !self.update.as_ref().is_some_and(update::Ready::still_there) {
                    self.update = None;
                    if update::again_after_refusal() {
                        self.check_updates(ctx, true);
                    }
                }
            }
        }
    }

    /// Help > Check for updates.
    fn check_updates_now(&mut self, ctx: &egui::Context) {
        if let Some(r) = &self.update {
            let found = if r.in_store() { "update-found-store" } else { "update-found" };
            self.update_note = Some(self.i18n.t_args(found, &[("version", &r.version)]).into());
            return;
        }
        // A normal check: one look again after a refused update is allowed anew (S8).
        update::normal_check();
        let id = if self.check_updates(ctx, true) { "update-checking" } else { crate::update::not_updated_note() };
        self.update_note = Some(self.i18n.t(id).into());
    }

    /// Tools > Create desktop icon (#210): made, already there, or why not, in a message.
    fn desktop_icon(&mut self) {
        use crate::desktop_icon::Made;
        let made = crate::desktop_icon::create();
        log!("desktop icon: {made:?}");
        let (text, warning) = match &made {
            Ok(Made::Made(name)) => (self.i18n.t_args("desktop-icon-made", &[("name", &crate::save_dialogs::md(name))]), false),
            Ok(Made::There) => (self.i18n.t("desktop-icon-there"), false),
            Err(e) => (format!("{}\n\n{e}", self.i18n.t("desktop-icon-failed")), true),
        };
        let notice = crate::save_dialogs::Notice::new(self.i18n.t("menu-desktop-icon"), text);
        self.notice = Some(crate::save_dialogs::Notice { warning, help: Some("help:options"), ..notice });
    }
}

#[cfg(test)]
mod tests {
    use super::Act;
    use crate::audit_family_1::{Harness, folder, own_folder};
    use eframe::egui;

    /// What `ask` wants of the window, at full screen or not (`full`): in, out, or nothing.
    /// Some frames after it, for those drawn ahead with DirectX 12 (`viewer::enter_full`).
    fn asked(h: &mut Harness, full: bool, ask: fn(&mut Harness)) -> Option<bool> {
        h.full = full;
        h.frame(Vec::new());
        h.full_wanted = None;
        ask(h);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        h.full_wanted
    }

    /// #358: View > Full screen and the viewer's right-click menu (`Act::FullScreen`, run by
    /// `App::run`) ask for full screen as F11 does, from the grid and from the viewer; at full
    /// screen they ask to leave it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn full_screen_entry_asks_what_f11_asks() {
        if own_folder("actions::tests::full_screen_entry_asks_what_f11_asks") {
            return;
        }
        let mut h = Harness::new(&folder("full-entry", &["a.png", "b.png"]));
        let entry: fn(&mut Harness) = |h| {
            h.app.act = Some(Act::FullScreen);
            h.frame(Vec::new());
        };
        let f11: fn(&mut Harness) = |h| h.key(egui::Key::F11);
        for place in ["grid", "viewer"] {
            if place == "viewer" {
                h.app.activate(0);
                h.until(|app| app.zoom_of == Some(0), "a.png shown");
            }
            for (full, wanted) in [(false, Some(true)), (true, Some(false))] {
                assert_eq!(asked(&mut h, full, f11), wanted, "F11 in the {place}, at full screen: {full}");
                assert_eq!(asked(&mut h, full, entry), wanted, "the entry in the {place}, at full screen: {full}");
            }
            assert!(h.app.viewing.is_some() == (place == "viewer"), "still in the {place}");
        }
    }

    /// Ctrl+Shift+S, and the file Save as… opened on, if it did (closed again).
    fn save_as_by_key(h: &mut Harness) -> Option<String> {
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        h.frame(Vec::new());
        h.app.convert.take().map(|w| w.path.rsplit('/').next().unwrap().to_string())
    }

    /// CSG (Piero, 24/12): Ctrl+Shift+S works in the grid too, as File > Save as… there: on the one
    /// picture, 3D model or drawing among the files chosen, on nothing where the entry is off (two of
    /// them, none, in a trash), nor while typing in a field. Ctrl+S alone does nothing in the grid.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn save_as_by_its_key_in_the_grid() {
        if own_folder("actions::tests::save_as_by_its_key_in_the_grid") {
            return;
        }
        let dir = folder("save-as-key", &["a.png", "b.png"]);
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::fs::write(dir.join("m.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        // Never played: only its name says it is a video.
        std::fs::write(dir.join("v.avi"), b"made up for the test").unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 4 && a.listing_dirs() == 1, "the folder listed");
        let root = h.app.dir.clone();
        let cases: [(&[&str], Option<&str>); 8] = [
            (&["a.png"], Some("a.png")),
            (&["m.obj"], Some("m.obj")),
            (&["a.png", "v.avi", "sub/"], Some("a.png")),
            (&["a.png", "b.png"], None),
            (&["a.png", "m.obj"], None),
            (&["v.avi"], None),
            (&["sub/"], None),
            (&[], None),
        ];
        for (chosen, opened) in cases {
            h.app.marked.clear();
            (h.app.cursor, h.app.focus) = (false, crate::Focus::Grid);
            for name in chosen {
                h.app.marked.insert(format!("{root}{name}"));
            }
            h.frame(Vec::new());
            assert_eq!(h.app.save_as_off().is_none(), opened.is_some(), "the menu's entry on {chosen:?}");
            assert_eq!(save_as_by_key(&mut h).as_deref(), opened, "the key on {chosen:?}");
            h.app.act = opened.map(|_| Act::Convert(None));
            h.frame(Vec::new());
            assert_eq!(h.app.convert.take().map(|w| w.path), opened.map(|o| format!("{root}{o}")), "the menu on {chosen:?}");
        }
        h.app.marked.clear();
        h.app.marked.insert(format!("{root}a.png"));
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.frame(Vec::new());
        assert!(h.app.convert.is_none() && !h.app.asking(), "Ctrl+S alone in the grid");
        // Typing an address: nothing opens. Out of the field it does again.
        h.ctx.memory_mut(|m| m.request_focus(crate::menu::address_id()));
        h.frame(Vec::new());
        assert_eq!(save_as_by_key(&mut h), None, "typing in the address bar");
        h.blur();
        h.frame(Vec::new());
        assert_eq!(save_as_by_key(&mut h).as_deref(), Some("a.png"));

        // In the viewer as before: the picture shown.
        h.app.activate(h.app.listing_dirs() + 1);
        h.until(|a| a.viewing == Some(1) && a.zoom_of == Some(1), "b.png shown");
        assert_eq!(save_as_by_key(&mut h).as_deref(), Some("b.png"), "in the viewer");

        let mut h = Harness::new(&folder(&format!("save-as-key-trash/{}", crate::trash::TRASH_DIR), &["a.png"]));
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.frame(Vec::new());
        assert!(h.app.chosen_in_trash() && h.app.save_as_off().is_some(), "a.png of the trash not chosen");
        assert_eq!(save_as_by_key(&mut h), None, "in a trash");
    }

    /// S8 of 28/11 (Windows, an update changed after it arrived): the file was refused and
    /// removed, but the red button "Install … and restart" stayed, and a second click said "file
    /// not found". The button goes, and the update is looked for again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_refused_update_takes_its_button_away() {
        if own_folder("actions::tests::a_refused_update_takes_its_button_away") {
            return;
        }
        let dir = folder("refused-update", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.update = Some(crate::update::tests::refused_ready(&dir));
        h.app.install_update(&h.ctx.clone());
        assert!(h.app.error.is_some(), "the refusal not said");
        assert!(h.app.update.is_none(), "the red button stayed for a file already removed");
    }

    /// S8: an update refused again after the one look made by itself is not looked for again
    /// until a normal check: a file changed each time it arrives was downloaded and refused without
    /// end, one click each time.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_refused_update_is_looked_for_once() {
        use std::sync::atomic::Ordering;
        if own_folder("actions::tests::a_refused_update_is_looked_for_once") {
            return;
        }
        let dir = folder("refused-twice", &["a.png"]);
        let mut h = Harness::new(&dir);
        crate::update::normal_check();
        crate::update::LOOKS_AGAIN.store(0, Ordering::Relaxed);
        for _ in 0..3 {
            h.app.update = Some(crate::update::tests::refused_ready(&dir));
            h.app.install_update(&h.ctx.clone());
            assert!(h.app.update.is_none(), "the red button stayed");
        }
        assert_eq!(crate::update::LOOKS_AGAIN.load(Ordering::Relaxed), 1, "looked for again after every refusal");
    }
}

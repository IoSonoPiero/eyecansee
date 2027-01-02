# Tests left out of `cargo test` (`#[ignore]`)

Each test marked `#[ignore]` says why in its reason; here, which of them to run before each
release and what they need. The others are measures, or need files of one's own, and run by
hand when their part of the program changes. `cargo test` checks that every ignored test of
`src/` and `pdf-engine/` is named here (`src/ignored_list.rs`): a new one goes in a group.

Run one: `cargo test --release <name> -- --ignored --nocapture` (`--no-default-features --features heif,magick` on Windows).

## Every release, on Linux, nothing to plug in

The downloaded components, the update and FFmpeg's options, with the system's FFmpeg and libmpv:

```bash
cargo test --release -- --ignored --nocapture <name>   # one name at a time, or several
```

`ffmpeg_matrix_live` also on Windows (the rule on FFmpeg's options).

- `component_live` (src/component.rs): downloads the real component
- `ffmpeg_component_live` (src/component.rs): downloads the real component
- `occt_component_live` (src/component.rs): downloads the real component
- `magick_component_unpacked_live` (src/component.rs): downloads the real component
- `pdf_component_live` (src/component.rs): downloads the real component, and draws with it; EYECANSEE_PDF_ENGINE_FOLDER=<folder of an older engine, pdf-engine-8193-5>: as an update
- `update_live` (src/update.rs): downloads the real latest release
- `other_programs_open_it_live` (src/crypt/tests/unix.rs): 20 GB of disk, and `age`, `unzip` and `7z` installed, which open what EyeCanSee encrypts, also over 4 GB; EYECANSEE_CRYPT_LIVE=<folder>, on a real disk: what it makes there is removed
- `ffmpeg_matrix_live` (src/audio_convert.rs, src/ffmpeg.rs): needs FFmpeg
- `system_ffmpeg_live` (src/ffmpeg.rs): needs the system's FFmpeg
- `system_mpv_live` (src/mpv_load.rs): needs the system's libmpv
- `audio_jobs_live` (src/audio_job.rs): needs FFmpeg
- `convert_through_names_taken_first_live` (src/batch.rs): needs FFmpeg
- `ffmpeg_with_this_computer_full_live` (src/ffmpeg_files/on_stick.rs): needs FFmpeg
- `heic_live` (src/heic_write/live.rs): needs FFmpeg with libx265 or libkvazaar
- `heic_keeps_no_picture_live` (src/edit/save/tests/embedded/others.rs): needs FFmpeg with libx265 or libkvazaar: no picture of the original in the metadata of an edited copy
- `video_turn_live` (src/video_turn.rs): needs FFmpeg
- `video_saved_turned_live` (src/video_turn.rs): needs FFmpeg
- `damaged_matroska_turned_live` (src/video_turn.rs): needs FFmpeg 6.1 or later, with libx264, libvpx and libopus; makes its own files (D454)
- `playlist_live` (src/ffmpeg/playlist.rs): needs FFmpeg; makes its own files, and says whether that FFmpeg follows a list of files named as a video, which the program never gives it
- `cc_close_during_a_conversion_live` (src/quit_convert.rs): needs FFmpeg with an AV1 or VP9 encoder
- `track_choice_as_before_live` (src/mpv_player.rs): needs libmpv and FFmpeg
- `tracks_live` (src/mpv_tracks.rs): needs libmpv and FFmpeg
- `line_under_way_live` (src/mpv_tracks.rs): needs libmpv and FFmpeg
- `chapters_live` (src/mpv_player.rs): needs libmpv, and FFmpeg or EYECANSEE_CHAPTERS
- `text_live` (src/model_text.rs): needs the system's fonts
- `a_start_in_another_pid_namespace_hands_over` (src/single.rs): needs unshare and user namespaces open to users: cargo test a_start_in_another_pid_namespace -- --ignored
- `a_disk_unmounted_goes_home_live` (src/folder_gone.rs): needs unshare and user namespaces open to users: cargo test --no-run, then unshare --user --map-root-user --mount <the test program> --ignored --exact folder_gone::tests::a_disk_unmounted_goes_home_live
- `p1_the_helper_starts_only_as_it_closes_live` (src/update/at_close/live.rs): opens a window for a few seconds, on a Wayland screen of its own: `dbus-run-session -- mutter --headless --no-x11 --virtual-monitor 1920x1080 --wayland-display ecs-test -- env -u DISPLAY WAYLAND_DISPLAY=ecs-test cargo test p1_the_helper_starts -- --ignored --nocapture` (the update of an AppImage, with made-up files: nothing downloaded)
- `a_window_not_shown_asks_before_it_closes_live` (src/window_close/hidden/live.rs): opens windows for a few seconds, on a Wayland screen of its own: `dbus-run-session -- mutter --headless --no-x11 --virtual-monitor 1920x1080 --wayland-display ecs-test -- env -u DISPLAY WAYLAND_DISPLAY=ecs-test cargo test a_window_not_shown -- --ignored --nocapture` (a window minimized, then one covered whole by another, each closed with a picture turned and not saved)
- `a_million_pages_in_less_than_a_frame` (src/pdf_column/tests.rs): a time, with the feature pdf: cargo test --release --features heif,magick,pdf a_million_pages -- --ignored --nocapture

## Every release, with the test phone or the test server

The phone by its serial (`EYECANSEE_MTP=<serial>`, `EYECANSEE_MTP_BIG` for the big copies); the server is only the test container on this computer, given as `EYECANSEE_SFTP=sftp://<user>:<password>@127.0.0.1:<port>/<folder>/` and `EYECANSEE_FTP=ftp://…`, never written in a file. With `EYECANSEE_SFTP` goes `EYECANSEE_SSH_DIR=<folder>`, a folder in place of `~/.ssh` with the server in its `known_hosts`. The tests refuse, saying why, any other server than `127.0.0.1` and `localhost`, a gvfs mount of another server, and `~/.ssh` with its keys (`src/test_live.rs`).

`tools/live-tests.sh` runs all of these the same way at the start of each cycle, and by group: `phone`, `sftp`, `ftp`, `gvfs`, `disks`, `killed` (none named: all). It takes the tests of this section by the variables a line names; one that a test can do without goes in brackets. What is missing is said "skipped: why", never passed; it ends with an error if a test failed. With `EYECANSEE_KILLED_SAY=1` a test of the group `killed` says each of its kills and what it left, not only those that left something wrong (`--nocapture`).

- `mtp_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_copy_inside_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_copy_cancel_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_copy_replace_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mt62_part_left_live` (src/mtp/part_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>]
- `mt62_saved_twice_live` (src/mtp/part_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>]
- `mt62_name_refused_live` (src/mtp/part_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>]
- `mt62_copied_live` (src/mtp/part_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>]
- `d319_name_with_a_dot_live` (src/mtp/part_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>]; also on its memory card (EYECANSEE_MTP_STORAGE=1), which is where it failed
- `p267_unplugged_during_a_copy_live` (src/mtp/part_live.rs): needs the phone with USB debugging on and `adb`, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>]: its "File transfer" is switched off by adb while 1 GiB is written to it, then while 512 MiB are read from it, as with the cable pulled, and on again after each
- `p267_unplugged_during_a_paste_live` (src/mtp/part_live.rs): needs the same: five files of 48 MiB pasted from it into a folder of this computer, its "File transfer" off by adb half way through the third; the paste stops there, those that arrived are whole, nothing else is left
- `mtp_save_live` (src/loader.rs): needs the phone, EYECANSEE_MTP=<serial>
- `not_made_live` (src/transfer/not_made_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>] (Linux: a folder and a file the phone does not make, pasted twice)
- `long_name_saved_over_live` (src/transfer/not_made_live.rs): needs the phone, EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>] (Linux: Save over a name of 250 characters)
- `restore_all_mtp_live` (src/loader/trash_folders.rs): needs the phone, EYECANSEE_MTP=<serial>
- `c1b_close_eyecansee_live` (src/mtp/left/closing.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG (Linux: a copy inside the phone left by Close EyeCanSee)
- `mute_after_a_cut_read_live` (src/mtp/leftover.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG=<path of a file of 64 MB or more> (not on Windows: a process killed while it reads that file, then the phone must list within 20 s)
- `dt_pasted_on_a_phone_live` (src/transfer/dated_phone.rs): needs the phone, EYECANSEE_MTP=<serial>
- `spb_phone_live` (src/transfer/grown/before_going_live.rs): needs the phone, EYECANSEE_MTP=<serial>, and adb: moves inside the phone, and from the phone with a file that grows once copied
- `mt42_cancel_to_phone_live` (src/transfer/mt42_live.rs): needs the phone, EYECANSEE_MTP=<serial> MT42_SIZE=<bytes>
- `closing_a_phone_read_live` (src/video_read.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_big_file_across_live` (src/transfer/through_pc.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG
- `mtp_cancel_while_reading_live` (src/transfer/through_pc.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG
- `sftp_live` (src/sftp.rs): needs a real SFTP server: EYECANSEE_SFTP
- `ftp_live` (src/sftp.rs): needs a real FTP server: EYECANSEE_FTP
- `sftp_cut_live` (src/sftp.rs): needs a real SFTP server: EYECANSEE_SFTP
- `sftp_large_pieces_live` (src/sftp/tests/limits_live.rs): needs a real SFTP server, best one whose limits allow reads of 256 KiB and more: EYECANSEE_SFTP
- `restore_all_sftp_live` (src/loader/trash_folders.rs): needs a real SFTP server: EYECANSEE_SFTP
- `restore_all_ftp_live` (src/loader/trash_folders.rs): needs a real FTP server: EYECANSEE_FTP
- `restore_over_mtp_live` (src/restore_over/live.rs): needs the phone, EYECANSEE_MTP=<serial>
- `restore_over_sftp_live` (src/restore_over/live.rs): needs a real SFTP server: EYECANSEE_SFTP; with EYECANSEE_LINK=<a folder there>, made for it with "to/in.jpg" and the link "l.jpg" to "to", a link in the way too
- `restore_over_ftp_live` (src/restore_over/live.rs): needs a real FTP server: EYECANSEE_FTP [EYECANSEE_LINK, as above]
- `cut_halfway_sftp_live` (src/aside_back/tests.rs): needs a real SFTP server: EYECANSEE_SFTP
- `cut_halfway_ftp_live` (src/aside_back/tests.rs): needs a real FTP server: EYECANSEE_FTP
- `restore_over_gvfs_live` (src/restore_over/live.rs): needs a folder of a gvfs mount, a phone's or the server's: EYECANSEE_GVFS_DIR [EYECANSEE_LINK, as above]
- `sidecars_live` (src/sidecar_follow.rs): needs a real SFTP server: EYECANSEE_SFTP
- `edit_server_live` (src/kept.rs): needs a real server or the phone: EYECANSEE_SFTP, EYECANSEE_FTP or EYECANSEE_MTP
- `pages_on_a_server_live` (src/pages_jobs/tests.rs): needs a server: EYECANSEE_SFTP or EYECANSEE_FTP
- `leave_server_live` (src/save_dialogs/leave_tests.rs): needs a real server: EYECANSEE_SFTP or EYECANSEE_FTP
- `unused_folder_server_live` (src/batch/made_dir.rs): needs a real server: EYECANSEE_SFTP or EYECANSEE_FTP
- `spg_two_disks_live` (src/transfer/grown.rs): a folder moved between two real disks, a file growing after its size was read: EYECANSEE_OTHER_DISK=<a folder of another disk than TMPDIR>
- `spg_sftp_live` (src/transfer/grown.rs): files moved from the SFTP server of the test container on this computer, one growing after its size was read, in a new folder that is deleted: EYECANSEE_SFTP
- `datsrv_sftp_live` (src/transfer/dates/tests/servers.rs): files copied and moved to a real SFTP server keep their dates, in a new folder that is deleted: EYECANSEE_SFTP
- `datsrv_ftp_live` (src/transfer/dates/tests/servers.rs): the same on a real FTP server that takes dates (MFMT): EYECANSEE_FTP
- `spv_gvfs_live` (src/transfer/grown.rs): a move into a folder mounted by gvfs, of a server that refuses late.jpg at its end: EYECANSEE_GVFS_DIR
- `spa_two_disks_live` (src/file_undo.rs): the undo of a folder moved between two real disks, a file arriving in it meanwhile: EYECANSEE_OTHER_DISK=<a folder of another disk than TMPDIR>
- `d16d_stopped_server_live` (src/transfer/stopped.rs): a paste stopped on the SFTP server of the test container on this computer leaves nothing of the file under way (D16D): Cancel, an original cut short, a name taken before the last rename, also with the connection dropped, folders too; in a new folder that is deleted, files of 96 MB: EYECANSEE_SFTP, --nocapture
- `save_live_gvfs` (src/loader.rs): needs a file on a gvfs mount: EYECANSEE_GVFS_FILE
- `convert_a_video_live` (src/killed/saved.rs): EyeCanSee killed halfway through the conversion of a video: needs FFmpeg
* `killed::pasted` (src/killed/pasted.rs): killed halfway: Copy and Move, in `cargo test` too
* `killed::saved` (src/killed/saved.rs): killed halfway: Save, Save as…, a PDF, Convert, in `cargo test` too
* `killed::crypted` (src/killed/crypted.rs): killed halfway: Encrypt and Decrypt, in `cargo test` too
* `update::killed` (src/update/killed.rs): killed halfway: the update, in `cargo test` too

## Every release, on Windows

In the Windows test machine, with the test executable built there (`--no-default-features --features heif,magick`).

- `quoted_paths_run_in_powershell_live` (src/update.rs): runs PowerShell
- `zip_script_runs_in_powershell_live` (src/update.rs): runs PowerShell
- `desktop_icon_live` (src/desktop_icon_win.rs): Windows shell, in a VM
- `smooth_live_passes_as_the_processor` (src/smooth_gpu/live.rs): the filter of pictures shown smaller, on every card DirectX 12 lists, the software one too: in Windows 10 and 11, --nocapture for the names of the cards (on Linux with Vulkan)
- `registry_live` (src/system_theme/registry.rs): reads this PC's registry
- `mtp_wpd_copy_probe_live` (src/mtp/probe.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG
- `mtp_wpd_copy_inside_live` (src/mtp/probe.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG
- `c1_copy_left_removed_live` (src/mtp/left/tests.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG (Windows only: Linux leaves the copy by closing, c1b_close_eyecansee_live)
- `magick_component_live` (src/component.rs): downloads the real component
- `a_folder_past_260_characters_updates_live` (src/watch.rs): a folder past the 260 characters of Windows' old limit, open in the grid, updates by itself (TD12B); it says how the watcher alone fares: --nocapture
- `delete_past_260_characters_live` (src/file_undo/tests/long_paths.rs): what Delete does with a path past the 260 characters of Windows' old limit (D231), in the real Recycle Bin of a test machine: only its own made-up files, taken out at the end; printed: --nocapture
- `undo_of_a_replace_past_260_characters_live` (src/file_undo/tests/long_paths.rs): the same for a file replaced by a paste and its Undo (D231), in the real Recycle Bin of a test machine
- `drag_out_past_260_characters_live` (src/drag_out/ole.rs): the path another program gets from a drag out of the window past 260 characters, and what opens it (D231); no mouse
- `ctrl_v_while_the_photo_is_copied_live` (src/clip_keys/live.rs): the real clipboard of Windows, in the session of a VM (it writes over what is copied there): Ctrl + V while a large photo goes on it pastes the files and the photo is copied; the copy broken by a read, then the files pasted all the same (D237): --nocapture, --profile prova or --release
- `a_folder_of_a_windows_share_is_a_place_live` (src/place_watch.rs): needs the share \\localhost\C$ (administrator)
- `crypt_read_only_live` (src/crypt/tests/win.rs): changes attributes of files
- `crypt_name_refused_live` (src/crypt/tests/win.rs): icacls
- `an_encrypted_file_replaced_stays_encrypted` (src/replace/local.rs): Windows Pro, a disk with EFS (`cipher`), which makes a certificate of the user if there is none: a file encrypted by Windows and replaced by a paste, the old one to the trash, stays encrypted
- `an_encrypted_file_left_in_clear_is_written_down` (src/replace/local.rs): the same needs, in a folder where a `Desktop.ini` then refuses the encryption: the new file is in clear, and that is to be told
- `crypt_compressed_live` (src/crypt/tests/win.rs): compact
- `crypt_holes_live` (src/crypt/tests/win.rs): fsutil
- `crypt_encrypted_by_windows_live` (src/crypt/tests/win.rs): cipher (EFS, not in Windows Home), in the session: through SSH Windows may not open the user's key, and the test says SKIPPED
- `crypt_open_elsewhere_live` (src/crypt/tests/win.rs): starts PowerShell
- `crypt_links_put_after_the_check_live` (src/crypt/tests/win.rs): mklink and links to files (administrator, or developer mode)
- `crypt_long_path_live` (src/crypt/tests/win.rs): needs a disk with NTFS
- `crypt_network_folder_live` (src/crypt/tests/win.rs): needs the share \\localhost\C$ (administrator)

## Every release, with the PDF engine of the published add-on

The real engine through EyeCanSee's side (`Engine::start`, the protocol, on Windows the job and the console), on a PDF the test writes, with the engine of the add-on users download: `EYECANSEE_PDF_ENGINE=<components folder>/pdf-engine-<version>/eyecansee-pdf-engine` (`.exe` on Windows), the folder the test copy has downloaded. `cargo test` runs the same tests against a pretend engine (the test program itself, `src/pdf_engine/tests/fake_engine.rs`) on Linux and Windows (audit 15/12 P.3).

On Linux: `cargo test --release <name> -- --ignored --nocapture`.

- `pdf_engine_live` (src/pdf_engine/tests/live.rs): needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE
- `shown_as_printed_live` (src/print/pdf_pages.rs): needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE
- `pdf_engine_text_live` (src/pdf_engine/tests/live.rs): needs the PDF engine 1.2 built from pdf-engine/ (#425), for the characters, the text and the search through it: EYECANSEE_PDF_ENGINE
- `pdf_engine_password_live` (src/pdf_engine/tests/live.rs): needs the PDF engine 1.4 (add-on 8193-5 or later, or a build of pdf-engine/), for the password of a PDF that asks one to be opened (PDFPW, #425): EYECANSEE_PDF_ENGINE
- `pdf_engine_write_live` (src/pdf_engine/tests/live.rs): needs the PDF engine 1.5 (add-on 8206-3 or later, or a build of pdf-engine/), for a new PDF with some pages of another, moved and turned, and one before it, which says it does not know the request: EYECANSEE_PDF_ENGINE, EYECANSEE_PDF_ENGINE_OLD=<8206-1 or 8206-2>, each on its own too
- `pdf_engine_words_live` (src/pdf_engine/tests/live.rs): needs the PDF engine 1.6 (add-on 8206-4 or later, or a build of pdf-engine/), for what may stay in a new PDF of the pages left out, said in protocol 3: EYECANSEE_PDF_ENGINE
- `pdf_engine_ocr_live` (src/pdf_engine/tests/ocr_live.rs): needs the PDF engine 1.7 (a build of pdf-engine/) and the OCR engine, for the text OCR finds in a PDF: EYECANSEE_PDF_ENGINE, EYECANSEE_OCR_ENGINE=<its program>, EYECANSEE_OCR_PAGES=<a folder with `fast/eng.traineddata`>; EYECANSEE_PDF_ENGINE_OLD=<an engine before 1.7> too, which says it does not know the requests
- `an_encrypted_pdf_saved_over_itself_live` (src/pdf_pages/save/tests/live.rs): needs the PDF engine of the add-on 8206-4 or later, or a build of pdf-engine/, for an encrypted PDF whose pages are taken out, turned and moved, saved over itself through the whole app (#453): EYECANSEE_PDF_ENGINE
- `a_pdf_saved_seen_by_the_engine_live` (src/convert/pdf_tests.rs): a TIFF of three pages saved as PDF from the viewer (#22), which then shows it with the engine: EYECANSEE_PDF_ENGINE

On Windows, in the session of the Windows test machine (not through SSH), with the test executable built there with `--no-default-features --features heif,magick,pdf,print`:

- `pdf_engine_held_live` (src/pdf_engine/job_tests.rs): Windows: the PDF engine built from pdf-engine/, counting and drawing inside its job object (#396): EYECANSEE_PDF_ENGINE
- `pdf_engine_without_a_console_live` (src/pdf_engine/job_tests.rs): Windows, in the session: the PDF engine starts with no console and no window, and answers as before (#396): EYECANSEE_PDF_ENGINE
- `pdf_engine_in_its_box_live` (src/pdf_engine/appcontainer_tests.rs): Windows, in the session (through SSH PDFium does not start in the box): the PDF engine built from pdf-engine/ in its AppContainer and its job, counting and drawing a PDF given as bytes, and kept from the user's PDF by its path (#396): EYECANSEE_PDF_ENGINE
- `many_at_once_make_the_profile` (src/pdf_engine/appcontainer_tests.rs): Windows, alone: the box's profile asked for by eight threads at once where there is none is made for all (#396)
- `pdf_engine_of_protocol_1_outside_its_box_live` (src/pdf_engine/appcontainer_tests.rs): Windows, also through SSH: the engine of the add-on published before protocol 2 (8206-1) does not work in the box and is started again outside it, once, where it counts and draws as before (#396): EYECANSEE_PDF_ENGINE_PUBLISHED=<its program>
- `pdf_engine_fonts_in_its_box_live` (src/pdf_engine/appcontainer_tests.rs): Windows, in the session: PDFs whose fonts are not in them drawn with the same pixels in the box as outside it, the system's fonts truly used (#396): EYECANSEE_PDF_ENGINE; EYECANSEE_TEST_USER_FONT=<a font installed for this user only> and EYECANSEE_TEST_PDF_FOLDER=<PDFs of the collection>, both optional
- `cancelled_in_the_queue_live` (src/print_win.rs): Windows: a print cancelled in the queue of the printer Microsoft Print to PDF, which must be installed (#385)

## By hand, when their part changes

Measures (in `--release`), files of one's own or of the private collection, devices other than the test phone. The private collection is the developer's (`notes/test-files`): its tests are left out on purpose, and the public zips of the [`test-files` release](https://github.com/IoSonoPiero/eyecansee/releases/tag/test-files) hold other files.
- `pdf_read_by_poppler_live` (src/encode/pdf/tests.rs): the PDFs of Save as… and Convert… (#22) read by other programs: needs poppler (pdfinfo, pdfimages, pdftoppm) and exiftool
- `one_pdf_read_by_poppler_live` (src/batch/pdf/tests.rs): the single PDF of several pictures of Convert… (#22), its pages counted and in order: needs poppler (pdfinfo, pdfimages, pdftoppm)
- `a_disk_full_leaves_nothing_live` (src/batch/pdf/tests.rs): Linux: the single PDF of Convert… (#22) on a made-up disk of 64 KB that fills up: `unshare --user --map-root-user --mount <test program> --ignored --exact batch::pdf::tests::a_disk_full_leaves_nothing_live`
- `ds2n_system_svgs_same_pixels_as_before` (src/decode/svg_layers.rs): the SVGs of the system, /usr/share, drawn now and as before DS2N: in --release

- `e16_real_svgs_are_all_read` (src/decode/svg_depth.rs): the SVGs of the system, /usr/share, and of the private collection, none refused by the counts made before they are read and drawn, with the most of each limit any of them takes: EYECANSEE_TEST_FILES, --nocapture
- `ds2n_system_svgs_within_the_limit` (src/decode/svg_layers.rs): the SVGs of the system, /usr/share: a long check, by hand
- `made_up_files_measured` (src/tiff_file/mark.rs): a measure: EYECANSEE_TIFF_MB and EYECANSEE_TIFF_PAGES, in --release
- `ocr_component_served_live` (src/component.rs): the OCR engine as built here, before it is in the release `components`: EYECANSEE_OCR_COMPONENT=<its archive>
- `occt_component_served_live` (src/component.rs): the CAD engine as built here, before it is in the release `components`: EYECANSEE_OCCT_COMPONENT=<its archive>, EYECANSEE_STEP_FILE, --nocapture
- `pdf_component_unpacked_live` (src/component.rs): the PDF engine built here (tools/build-pdf-engine-linux.sh), before it is published: `--features pdf`, EYECANSEE_PDF_COMPONENT=<archive>
- `td3_phone_thumbnails_live` (src/thumb_queue/td3_live.rs): a measure of TD3 (the thumbnails of a phone's photos), needs the phone, EYECANSEE_MTP=<serial> and TD3_DIR
- `merge94_live` (src/transfer/merge94_live.rs): a measure of #94 (a merge where every file is replaced), on a real server or the phone: EYECANSEE_SFTP, or EYECANSEE_MTP=<serial> and MERGE94_DIR
- `spb_gvfs_live` (src/transfer/grown/before_going_live.rs): a move to a folder mounted by gvfs and back, of a server or of the phone (once each): EYECANSEE_GVFS_DIR
- `spb_move_speed_live` (src/transfer/grown/before_going_live.rs): a measure of the last look before an original goes (D330), on a real server: EYECANSEE_SFTP or EYECANSEE_FTP
- `d16d_speed_disk` (src/replace/fresh/speed.rs): a measure of D16D (the new files of a paste written under a hidden name first, beside the time under their own names from the start): 1000 files of 8 KB and 60 of 4 MB, TMPDIR on a real disk: by name, in --release, --nocapture
- `d16d_speed_sftp` (src/replace/fresh/speed.rs): the same measure on the pretend SFTP server of the tests (nothing to plug in), behind a line with a delay of 0, 5 and 20 ms: in --release, --nocapture
- `annsrv_cancel_measure` (src/transfer/cancel_server.rs): how long a paste to a server goes on after Cancel, on the pretend SFTP and FTP servers of the tests (nothing to plug in), behind slow lines: some minutes, --nocapture
- `d16d_speed_server_live` (src/replace/fresh/speed.rs): the same measure on the SFTP server of the test container on this computer, in a new folder that is deleted, with a file of 200 MB too: EYECANSEE_SFTP, in --release, --nocapture
- `sftp_read_speed_live` (src/sftp/tests/limits_live.rs): a measure of how fast a file is read from a real SFTP server (200 MiB whole and as a copy reads it, 262135 bytes 30 times), to compare two builds; an OpenSSH server on 127.0.0.1 will do: EYECANSEE_SFTP [EYECANSEE_SSH_KEY, EYECANSEE_SSH_DIR, EYECANSEE_SFTP_MB], in --release, --nocapture
- `d16d_stopped_here_live` (src/transfer/stopped.rs): a paste stopped on this computer (Cancel, an original cut short, a name taken before the last rename) while the disk writes a file of 512 MB, with nothing that makes it wait, leaves nothing of it (D16D): about 5 GB written in all, a file or two at a time, TMPDIR on a real disk
- `d16d_a_full_disk_live` (src/transfer/stopped.rs): Linux: a paste stopped by a real disk that fills up (a made-up disk of 8 MB, in memory) leaves nothing of the file under way, in every kind of paste (D16D): `unshare --user --map-root-user --mount <test program> --ignored --exact transfer::stopped::d16d_a_full_disk_live`
- `soschi_a_full_disk_live` (src/transfer/stopped.rs): Linux: the same disk, filled up while a photo is written into the one of a folder where no file can be made: that one stays as it was (SOSCHI): `unshare --user --map-root-user --mount <test program> --ignored --exact transfer::stopped::soschi_a_full_disk_live`
- `audit_2_1_phone_move_deletes_a_photo_taken_meanwhile` (src/audit_family_1.rs): audit 2.1 (#194): needs the phone, EYECANSEE_MTP=<serial>
- `audit_5_12_measure_a_pan_with_a_piece` (src/edit_page/frame_work.rs): a measure: by name, in --release
- `audit_5_12_measure_the_objects_drawn_again_at_every_pan` (src/edit/render.rs): a measure: by name, in --release
- `audit_6_15_b_hit_time` (src/model_measure.rs): a measure: by name, in --release
- `r6n_cost` (src/model_measure.rs): a measure: by name, in --release
- `audit_6_15_c_grid_time` (src/cad_measure.rs): a measure: by name, in --release
- `grid_frames_measure` (src/grid_list_tests.rs): a measure: the frames of a folder of 5000 files, with and without a screen reader, by name, in --release, --nocapture
- `audit_d3_live` (src/cad.rs): drawings of your own: EYECANSEE_CAD
- `audit_d4_nodes_live` (src/model_3mf.rs): models of your own: EYECANSEE_MODELS
- `audit_d6_work_live` (src/model.rs): models of your own: EYECANSEE_MODELS
- `audit_r6_cost` (src/model_measure/index.rs): only prints the times and the memory, large models: --release --nocapture
- `audit_s4_headers_live` (src/model_ply.rs): models of your own: EYECANSEE_PLY
- `axes_live` (src/model_export.rs): models of your own: EYECANSEE_AXES
- `real_cr3_live` (src/decode/magick_cr3.rs): CR3 photos of the private collection: EYECANSEE_CR3
- `count_of_a_full_cache_measured` (src/thumbcache.rs): a measure: the thumbnails of a full cache counted (1 GB, made up), TMPDIR on a real disk, in --release, --nocapture
- `bar_cost` (src/magick_addon.rs): a measure of time, printed with --nocapture
- `beyond_phone_samples` (src/edit/save/tests/beyond.rs): phone photos of the private collection
- `binary_as_before_live` (src/model_ply.rs): models of your own: EYECANSEE_PLY
- `cad_convert_live` (src/cad_convert.rs): drawings of your own: EYECANSEE_CAD
- `cad_live` (src/cad.rs): drawings of your own: EYECANSEE_CAD
- `cad_size_live` (src/cad.rs): drawings of your own: EYECANSEE_CAD_SIZE
- `counts_live` (src/cad_dxf/tests.rs): drawings of your own: EYECANSEE_CAD
- `records_live` (src/cad_dwg/tests.rs): drawings of your own: EYECANSEE_CAD
- `copy_jobs_live` (src/audio_job.rs): needs FFmpeg and a video: EYECANSEE_VIDEO
- `mp4_tags_live` (src/mp4/tags_tests.rs): videos of your own: EYECANSEE_TAGS_IN, EYECANSEE_TAGS_OUT
- `count_time_live` (src/model_limit.rs): a measure: EYECANSEE_COUNT_FILES, in --release
- `counted_live` (src/model_gltf.rs): models of your own: EYECANSEE_GLTF
- `damaged_files_live` (src/ffmpeg/unread.rs): needs FFmpeg and a folder of videos and audio files, damaged or not (read only): EYECANSEE_DAMAGED; every one FFmpeg ends with 0 is kept, whole or cut short (VIDMOT)
- `declared_is_the_picture_live` (src/raw_size.rs): the private collection, every RAW under EYECANSEE_SAMPLES (read only): for the CR2, CR3, CRW, MRW and IIQ files the first size read before rawler (the one checked against the limit) is the size of the picture rawler gives; fails if one of the five formats has no file: `EYECANSEE_SAMPLES=<folder> cargo test declared_is_the_picture_live -- --ignored --nocapture`
- `crw_portrait_live` (src/raw_meta.rs): a RAW of the private collection
- `cups_margins_live` (src/print/cups.rs): needs CUPS on this computer and a print queue: EYECANSEE_PRINTER (and EYECANSEE_PAPER, EYECANSEE_PAPER_MM for a paper other than A4); reads only, prints nothing
- `devices_now` (src/devices.rs): prints the devices of this computer
- `draco_opens_in_debug_live` (src/model_gltf_unpack.rs): a model of the private collection: EYECANSEE_FERRARI
- `draco_without_a_panic_live` (src/model_gltf_unpack.rs): models of your own: EYECANSEE_DRACO
- `drag_server_live` (src/drag.rs): needs a real SFTP server: EYECANSEE_SFTP
- `export_big_live` (src/model_export.rs): a measure: EYECANSEE_BIG_KIND, in --release
- `far_film_thumbnail` (src/still_reads.rs): a film of your own on a network, without an index: libmpv and EYECANSEE_FAR_FILM, with LD_PRELOAD=<the shim> also from the file
- `fbx_memory_live` (src/model_fbx.rs): models of your own: EYECANSEE_FBX_FILES
- `ffmpeg_live` (src/ffmpeg.rs): needs FFmpeg and a video: EYECANSEE_VIDEO
- `formats_for_191` (src/model_ply.rs): writes the files for peak_live_191: EYECANSEE_PROBE, EYECANSEE_PROBE_OUT
- `formats_outcome_live` (src/decode.rs): files of your own: EYECANSEE_SAMPLES
- `frame_live` (src/video_frame.rs): needs libmpv and a video: EYECANSEE_FRAME_VIDEO
- `ftl_link_to_a_folder_on_the_virtual_phone` (src/mtp.rs): what mtp-rs's virtual phone does with a link to a folder, printed only
- `abort_live` (src/ftp/tests/aborts.rs): a real FTP server with big.bin (8 MiB of made-up bytes; vsftpd, pyftpdlib, ProFTPD in throwaway containers): EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `ftl_proftpd_live` (src/ftp/tests/links_off.rs): needs the ProFTPD of a test container, with ShowSymlinks off and on: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `ftprb_proftpd_live` (src/ftp/tests/broken_links.rs): needs the ProFTPD of a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD, _SYMLINKS
- `ftplf_proftpd_live` (src/ftp/tests/file_links.rs): needs the ProFTPD of a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `arrow_live` (src/ftp/tests/arrow_names.rs): links with " -> " in their names, on a real FTP server in a test container with the data made (vsftpd, pyftpdlib, ProFTPD): the size LIST gives them, their names, and a deletion for good of each: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `an_original_hidden_by_a_real_server_live` (src/job_log/tests.rs): needs an FTP server of a test container that leaves the names with a dot out of its listings (vsftpd): EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `links_live` (src/ftp/tests/links_listed.rs): a real FTP server with made-up data (vsftpd, pyftpdlib, ProFTPD with ShowSymlinks on and off, in throwaway containers): EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD, EYECANSEE_FTP_DIR
- `spaces_live` (src/ftp/tests/links_listed.rs): names with a space at an end beside a link, on a real FTP server with made-up data (the servers of `links_live`); prints what went, to compare with the server's own files: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD, EYECANSEE_FTP_DIR
- `synftp_live` (src/ftp/tests/folders_asked.rs): written for a Synology NAS, now only on a test container (`src/test_live.rs`) with the data made before over SFTP, links included: folders told from links, deleted, put in the trash and cut: EYECANSEE_FTP
- `spaces_vsftpd_live` (src/ftp/tests/spaces.rs): needs the vsftpd of a test container with the data made (names with a space in front, and with a dot): EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `hidden_names_ftp_live` (src/ftp/tests/hidden_live.rs): needs a real FTP server that leaves the names with a dot out of its lists (vsftpd as installed, in a throwaway container): every way to write under a name a hidden item has; in a folder of its own, made-up data: EYECANSEE_FTP
- `hidden_names_sftp_live` (src/ftp/tests/hidden_live.rs): the same on the SFTP server of the test container on this computer, to compare: EYECANSEE_SFTP
- `spl_links_live` (src/sftp/tests/file_links.rs): a folder with a real link to a file copied and moved from the SFTP server of the test container on this computer, in a new folder that is deleted: EYECANSEE_SFTP
- `ftpfc_live` (src/ftp/tests/files_told.rs): a link to a file beside the file, in the duplicates, on a real FTP server with made-up data (the Apache FtpServer, pyftpdlib and others in throwaway containers): EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD
- `the_class_of_the_window_shown` (src/window_options/x11_class.rs): the program itself on an X server without a screen: needs mutter, Xwayland, dbus-run-session and the program built (`cargo build`)
- `ftp_speeds` (src/still_reads.rs): a measure: libmpv and EYECANSEE_STILL_FILES
- `ftp_links_live` (src/ftp.rs): needs the FTP server of a test container: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD, _DIR
- `ftp_read_real_files` (src/ftp.rs): the private collection: notes/test-files or EYECANSEE_TEST_FILES
- `heic_files_live` (src/heic_write/live.rs): needs FFmpeg and files: EYECANSEE_HEIC_FILES
- `ifc_files_live` (src/model_ifc.rs): the private collection: notes/test-files or EYECANSEE_TEST_FILES; printed, to compare two versions of ifc-lite
- `in_another_pid_namespace` (src/single.rs): run by a_start_in_another_pid_namespace_hands_over
- `info_tags_live` (src/mpv.rs): needs libmpv and a video: EYECANSEE_VIDEO
- `listing_time_live` (src/source/local.rs): a measure: a folder to read again, EYECANSEE_LIST_DIR (on Windows one of the NAS)
- `layouts_live` (src/cad_layout.rs): a drawing of the private collection: EYECANSEE_LAYOUT
- `make_ico` (src/decode.rs): rewrites assets/eyecansee.ico: by name, when the SVG changes
- `matrix_as_ffmpeg_live` (src/video_turn.rs): needs FFmpeg and videos: EYECANSEE_VIDEOS
- `meta_files_live` (src/batch.rs): files of your own and exiftool: EYECANSEE_META_IN, EYECANSEE_META_OUT
- `meta_live` (src/meta_write.rs): files of your own and exiftool: EYECANSEE_META
- `model_export_live` (src/model_export.rs): models of your own: EYECANSEE_MODELS
- `model_parts_time` (src/render_gpu/prepare.rs): a model of the private collection, named by EYECANSEE_MODEL
- `models_live` (src/model.rs): models of your own: EYECANSEE_MODELS
- `motion_photo_turned` (src/edit/save/tests.rs): phone photos of the private collection
- `mtp_android_trash_live` (src/loader.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_big_file_inside_live` (src/transfer/through_pc.rs): needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG
- `mtp_delete_then_list` (src/loader.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_events_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_long_name_live` (src/loader.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_ten_deletes_live` (src/loader.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp_two_storages_live` (src/mtp.rs): needs the phone, EYECANSEE_MTP=<serial>
- `mtp42sd_live` (src/mtp/sd_live.rs): needs the phone with an SD card, EYECANSEE_MTP=<serial> MTP42SD_SIZE=<bytes> MTP42SD_RUN=<label>, and MTP42SD_PICTURES=<folder of pictures of the internal storage>/ if not `Download/BingWallpaper/`
- `mwg_live` (src/mwg/tests.rs): files of your own: EYECANSEE_MWG
- `nv_many_tiny_pictures` (src/cad_image.rs): a measure for NV other 9 (doubts of 16/12): by name, in --release, --nocapture
- `ocr_engine_held_in_live` (src/ocr_engine/live_tests.rs): the real OCR engine with little memory says so, and is stopped when asked (#507): EYECANSEE_OCR_ENGINE=<its program>, EYECANSEE_OCR_PAGES=<as `ocr_pages_read_live`>, --nocapture
- `ocr_clean_scan_live` (src/ocr_job/tests/live_tests.rs): needs the OCR engine: a clean scan loses no line (#507): EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<as `ocr_pages_read_live`, with `eng-page.png` and its `.txt`>, --nocapture
- `ocr_faint_lines_live` (src/ocr_job/tests/live_tests.rs): needs the PDF engine 1.7 (a build of pdf-engine/) and the OCR engine: a page drawn by the test, with lines nearly of the colour of its background among white ones, is read whole, as text and in its PDF (#507): EYECANSEE_PDF_ENGINE, EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<a folder with `fast/eng.traineddata`>, --nocapture
- `ocr_folder_with_any_name_live` (src/ocr_engine/live_tests.rs): the real OCR engine and a language in a folder whose name has a space and letters of no code page, given the picture as on Windows and as elsewhere, find the same (#507): EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<as `ocr_pages_read_live`>, --nocapture
- `ocr_in_shadow_live` (src/ocr_job/tests/live_tests.rs): needs the OCR engine: a page drawn by the test, half of it in shadow, is read whole (#507): EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<a folder with `fast/eng.traineddata`>, --nocapture
- `ocr_job_live` (src/ocr_job/tests/live_tests.rs): needs the PDF engine 1.7 (a build of pdf-engine/) and the OCR engine, for the whole work of the OCR (#507): a scanned PDF saved beside and over itself, photos in every orientation of the EXIF, the text of a part of a picture: EYECANSEE_PDF_ENGINE, EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<as `ocr_pages_read_live`, with `eng-page.png`>, --nocapture
- `ocr_pages_read_live` (src/ocr_engine/live_tests.rs): pages made for it read by the real OCR engine, as text and as PDF: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES=<a folder with `fast/` and `best/` (`ita.traineddata`…), and pages `<languages>-<name>.png` at 300 dpi each with its `.txt`>, --nocapture
- `ocr_pages_turned_live` (src/ocr_engine/live_tests.rs): the same pages, turned by quarters, are told how to be put upright: EYECANSEE_OCR_ENGINE, EYECANSEE_OCR_PAGES, --nocapture
- `ocr_list_signed_live` (src/ocr_langs/tests.rs): the list of the languages signed for the release `ocr`, before it is uploaded: EYECANSEE_OCR_LIST=<the folder of `ocr-languages.txt` and its `.minisig`>
- `occt_engine_cost_live` (src/occt_engine/live_tests.rs): the cost of the CAD engine as a program for each file (#175: its start, then each model read whole, with its bytes): EYECANSEE_OCCT, EYECANSEE_STEP, --nocapture
- `occt_engine_ends_with_eyecansee_live` (src/occt_engine/win_tests.rs): on Windows, the real CAD engine ends with an EyeCanSee ended from outside, and starts no other program (#175, its job object): EYECANSEE_OCCT, EYECANSEE_STEP_BIG=<a model that takes it some seconds>, --nocapture
- `occt_engine_low_cap_live` (src/occt_engine/live_tests.rs): the real CAD engine under low memory caps (120-400 MB, on Windows from 4) ends within seconds, never waited for until its time (#175: a thread of Open CASCADE's pool that could not start): EYECANSEE_OCCT, EYECANSEE_STEP_FILE=<nist_ftc_09_asme1_ap242-e1.stp of test-files>, --nocapture
- `occt_engine_parts_beside_by_path_live` (src/occt_engine/parts_live_tests.rs): the same when the parts are named by a path that stays in the folder, or by a whole path of any computer: EYECANSEE_OCCT, --nocapture
- `occt_engine_parts_beside_live` (src/occt_engine/parts_live_tests.rs): the real CAD engine reads the parts of a STEP assembly that are in files beside the one opened (all made up by the test): EYECANSEE_OCCT, --nocapture
- `occt_engine_parts_elsewhere_not_opened_live` (src/occt_engine/parts_live_tests.rs): on Linux, the files of other folders are not even opened by the engine, seen with inotify: EYECANSEE_OCCT, --nocapture
- `occt_engine_parts_of_parts_live` (src/occt_engine/parts_live_tests.rs): the same for the parts of a part, and a part that has itself or the file opened among its own: EYECANSEE_OCCT, --nocapture
- `occt_engine_parts_outside_live` (src/occt_engine/parts_live_tests.rs): a part named anywhere else than beside the file opened is missing, and the rest opens: EYECANSEE_OCCT, --nocapture
- `occt_engine_parts_windows_paths_live` (src/occt_engine/parts_live_tests.rs): on Windows, the parts of a file opened by a long path and from a network folder: EYECANSEE_OCCT, --nocapture
- `occt_engine_stopped_live` (src/occt_engine/win_tests.rs): on Windows, the real CAD engine is stopped after its time and none is left (#175): EYECANSEE_OCCT, EYECANSEE_STEP_BIG=<a model that takes it some seconds>, --nocapture
- `occt_engine_whole_or_nothing_live` (src/occt_engine/live_tests.rs): on Linux, the real CAD engine under memory caps from 262 to 700 MB gives the whole model or says its memory ran out, never a crash nor a part of the model: EYECANSEE_OCCT, EYECANSEE_STEP_FILE=<linkrods.step of test-files>, --nocapture
- `occt_live` (src/occt.rs): needs the CAD engine and models: EYECANSEE_OCCT, EYECANSEE_STEP
- `occt_long_path_live` (src/occt.rs): needs the CAD engine and a model: EYECANSEE_OCCT, EYECANSEE_STEP_FILE
- `eyecansee_in_no_job_live` (src/pdf_engine/job_tests.rs): Windows, in the session: EyeCanSee with a PDF, started where Windows lets its engine in no job, open for 25 s to see what it says (#396): EYECANSEE_EXE, EYECANSEE_TEST_PDF
- `one_size_live` (src/decode/shown_size/tests.rs): files of your own: EYECANSEE_SAMPLES
- `open_copy_leaves_the_runtime_free` (src/open_copy.rs): 16/12 OC2, 1 GB of memory and timing (a task of the runtime at most 50 ms late): --release, TMPDIR on a disk, --nocapture
- `pdf_engine_in_no_job_live` (src/pdf_engine/job_tests.rs): Windows, started by a program in no job object (a window of the session, not SSH): the PDF engine where Windows lets it in no job: it works with its own block on other programs, or is not used (#396): EYECANSEE_PDF_ENGINE
- `pdf_engine_old_live` (src/pdf_engine/tests/live.rs): needs the PDF engine 1.0 or 1.1 (add-on 8193-1 or 8193-2), to check that EyeCanSee still works with it and takes it as an engine without text: EYECANSEE_PDF_ENGINE_OLD
- `pdf_find_live` (src/pdf_find_view_tests.rs): needs the PDF engine 1.2 and the test files (#425): Ctrl+F through the whole app on long-600p.pdf and a scan, and the times on us-budget-1224p.pdf when there: EYECANSEE_PDF_ENGINE, EYECANSEE_TEST_FILES
- `peak_live_191` (src/model_ply.rs): a measure: one model a process, EYECANSEE_PROBE, in --release
- `peak_live_d1` (src/model_limit.rs): a measure: one model a process, EYECANSEE_PROBE, in --release
- `phone_move_of_300_files_timed` (src/audit_family_1.rs): measure (#194): needs the phone, EYECANSEE_MTP=<serial>
- `phone_samples` (src/edit/save/tests.rs): phone photos of the private collection
- `pictures_time_live` (src/model_gltf.rs): models of your own: EYECANSEE_GLTF
- `proftpd_links_live` (src/ftp/tests/proftpd_live.rs): a ProFTPD in a throwaway container on this computer, made-up user and data: EYECANSEE_FTP_HOST, EYECANSEE_FTP_PORT, EYECANSEE_FTP_USER, EYECANSEE_FTP_PASSWORD; with ShowSymlinks off it shows NV FTP 1 (doubts of 16/12)
- `proftpd_patterns_live` (src/ftp/tests/proftpd_live.rs): a ProFTPD in a throwaway container on this computer, made-up user and data: EYECANSEE_FTP_HOST, EYECANSEE_FTP_PORT, EYECANSEE_FTP_USER, EYECANSEE_FTP_PASSWORD; NV FTP 2 (doubts of 16/12)
- `proftpd_trash_live` (src/ftp/tests/proftpd_live.rs): a ProFTPD in a throwaway container on this computer, made-up user and data: EYECANSEE_FTP_HOST, EYECANSEE_FTP_PORT, EYECANSEE_FTP_USER, EYECANSEE_FTP_PASSWORD; with ShowSymlinks off it shows NV FTP 1 (doubts of 16/12)
- `psd_live` (src/psd.rs): files of your own: EYECANSEE_PSD
- `quebec_city_live` (src/meta.rs): a photo of the private collection
- `r1_measure_a_large_paste` (src/edit_page/frame_work.rs): a measure: by name, in --release
- `r1_measure_the_frames_with_a_piece` (src/edit_page/frame_work.rs): a measure: by name, in --release
- `raf_crop_refused_live` (src/raw_meta.rs): the private collection, the RAF files under EYECANSEE_SAMPLES (read only): with a crop two pixels wider than the sensor written in the copy in memory each is refused before rawler, and still shows a picture (ImageMagick's with `magick`, else the camera's own); prints the two sizes: `EYECANSEE_SAMPLES=<folder> cargo test raf_crop_refused_live -- --ignored --nocapture`
- `raw_header` (src/decode.rs): a measure: EYECANSEE_SAMPLES, in --release
- `raw_issue7_live` (src/decode.rs): RAW files of the private collection: EYECANSEE_RAW
- `raw_photos_by_content_live` (src/inside/tests.rs): RAW files of the private collection: EYECANSEE_RAW
- `raw_samples_live` (src/raw_size.rs): the private collection, every RAW under EYECANSEE_SAMPLES (read only): no real file is refused for its counts, and one line each (`RAW <name>`: the size of the metadata panel, the picture's size and a sum of its pixels, or its error) to compare before and after a change to `raw_size.rs`, `raw_counts.rs`, `raw_meta.rs` or to rawler's version: `EYECANSEE_SAMPLES=<folder> cargo test --profile prova raw_samples_live -- --ignored --nocapture | grep '^RAW ' > <file>`, then `diff` of the two files
- `reading_times_live` (src/read_live.rs): a measure on the phone (EYECANSEE_MTP) or a real server (EYECANSEE_SFTP)
- `names_refused_by_real_disks_live` (src/transfer/refused_names.rs): a folder on a FAT32, an exFAT and an NTFS image mounted where you can write: names with `:`, `?`, a blank at the end or more than 255 letters pasted, moved, typed: left out and named, the others there: EYECANSEE_NAMES_DIRS=<folder>:<folder>:<folder>
- `names_on_a_real_fat_live` (src/source/fat_names/live.rs): needs mtools and a FAT32 image mounted where you can write, read again from its file after each command (D460): EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `never_without_a_name_on_a_real_fat_live` (src/source/fat_names/live_gap.rs): the same image, read while Delete and Save run, 20 times each: no moment with nothing whole under a name, nor, for a file sent to the trash, with two names of the same bytes: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `never_without_a_copy_on_a_real_exfat_live` (src/source/fat_names/live_ex.rs): an exFAT image mounted where you can write, read in the same way while Delete copies a file to its trash, 20 times (D461): EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE
- `never_a_name_on_free_clusters_on_a_real_fat_live` (src/source/fat_names/live_gap.rs): the same FAT32 image, mounted with flush, read while Delete copies to the trash a file of a folder made since the disk was mounted, and while Save writes over one, 20 times each: no moment with a name on clusters that the table says free: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `never_a_name_on_free_clusters_on_a_real_exfat_live` (src/source/fat_names/live_ex.rs): the same on the exFAT image, with the map of the clusters taken: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE
- `never_half_a_trash_on_a_real_fat_live` (src/source/fat_names/live_gap.rs): the same FAT32 image, with no trash on it, read while the first deletion makes the trash, 20 times of one file and 20 of three together: no moment with the trash, "files" or "info" under a name whose cluster is not that folder yet: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `a_new_trash_is_whole_on_a_real_exfat_live` (src/source/fat_names/live_ex.rs): the same on the exFAT image, where those moments are counted and not asked to be none, and the trash is whole at the end: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE
- `a_group_never_loses_a_photo_on_a_real_fat_live` (src/source/fat_names/live_group.rs): the same FAT32 image, mounted with flush, read while Delete sends from 5 to 32 files to the trash together, 20 times with what is in them read and 20 with the names alone (D467): each photo whole under a name that shows it at each moment, no two names of the same bytes, none on clusters said free: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `a_group_never_loses_a_photo_on_a_real_exfat_live` (src/source/fat_names/live_group.rs): the same on the exFAT image: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE
- `moves_while_others_write_on_a_real_fat_live` (src/source/fat_names/live_beside.rs): the same FAT32 image, mounted with flush, read while Move, Rename and Undo run (SPOFAT), 20 times each alone, with a file written right between the rename and our writing, and with a `sync` there, and 200 with eight threads that write: how many runs had a moment with the file under no whole name, none alone nor with the `sync`: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE, EYECANSEE_LIVE_OUT=<the file for the counts>
- `moves_while_others_write_on_a_real_exfat_live` (src/source/fat_names/live_beside.rs): a measure, the same on the exFAT image: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE, EYECANSEE_LIVE_OUT
- `no_way_leaves_a_name_on_free_clusters_on_a_real_fat_live` (src/source/fat_names/live_ways.rs): the same FAT32 image, mounted with flush, read while files and folders are sent to the trash, restored, renamed, moved, deleted for good, saved, undone, encrypted, decrypted, and new folders made, 20 times each: no moment with a name on clusters said free, nor of a folder whose cluster is not it yet; EYECANSEE_LIVE_WAY: only those with this in their name: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE
- `no_way_leaves_a_name_on_free_clusters_on_a_real_exfat_live` (src/source/fat_names/live_ways.rs): the same on the exFAT image: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE
- `times_for_good_live` (src/source/fat_names/live_ways.rs): a measure, 200 photos of 200 KB and 20 of 5 MB deleted for good, moved to another disk and copied from it, five times each: EYECANSEE_FAT_DIR
- `times_to_move_on_the_disk_live` (src/source/fat_names/live_ways.rs): a measure, 200 photos of 200 KB, half of them with a sidecar, moved between two folders of the disk, three times, and how many files and folders are written: EYECANSEE_FAT_DIR=<a folder of the stick, FAT32 or exFAT, or of an image mounted>, EYECANSEE_LIVE_OUT=<the file for the times>; EYECANSEE_PRETEND=1: any folder, to try the test itself
- `times_to_save_a_large_video_live` (src/source/fat_names/live_ways.rs): a measure, Save over a video of 1 GB (EYECANSEE_SAVE_MB: another size), the original to the trash and for good, and the second name of the original made before; 3 GB free there and 1 GB in TMPDIR: the same variables
- `time_to_look_into_a_full_trash` (src/trash/system/copied_tests.rs): a measure, by name, nothing to plug in: what a trash of 10,000 files adds to the opening of a folder of a stick: EYECANSEE_LIVE_OUT=<the file for the times>
- `times_to_the_trash_live` (src/source/fat_names/live_ex.rs): a measure, 20 photos of 5 MB, 200 of 200 KB and a video of 200 MB, many at a time as Delete does it, one by one, and by the `trash` crate alone, and 20 saves over a photo of 5 MB, once with FAT32 and once with exFAT: EYECANSEE_FAT_DIR
- `the_trash_shared_with_gio_live` (src/trash/system/live.rs): `gio` in a session of the desktop (it keeps a `gio monitor` of its own open meanwhile), and a disk mounted where you can write, once with FAT32 and once with exFAT; only what comes from its own folder is touched in the trash: EYECANSEE_FAT_DIR
- `the_empty_file_left_goes_on_a_real_fat_live` (src/trash/system/live.rs): the FAT32 image: EYECANSEE_FAT_DIR
- `rename_only_case_caseless_live` (src/source.rs): needs a folder on FAT or exFAT: EYECANSEE_CASELESS_DIR
- `render_speed_live` (src/mpv.rs): a measure: libmpv and EYECANSEE_VIDEO, in --release
- `same_as_whole_live` (src/meta_read/tests.rs): files of your own: EYECANSEE_SAMPLES
- `samples` (src/decode.rs): files of your own: EYECANSEE_SAMPLES
- `tiffs_no_longer_given_to_imagemagick_live` (src/decode/tiff_rows.rs): every TIFF and RAW photo under EYECANSEE_SAMPLES (read only), one line each: none that ImageMagick opened is refused for rows that end early
- `save_live_convert_on_a_stick` (src/ffmpeg_files/on_stick.rs): needs FFmpeg and a USB stick: EYECANSEE_STICK
- `save_live_dir` (src/loader.rs): needs a folder on a stick: EYECANSEE_SAVE_DIR
- `save_live_excluded` (src/loader.rs): leaves its files to look at: EYECANSEE_SAVE_OUT
- `save_live_lossless` (src/loader.rs): leaves its files to look at: EYECANSEE_SAVE_OUT
- `save_live_readonly` (src/loader.rs): leaves its files to look at: EYECANSEE_SAVE_OUT
- `a_real_stick_known_on_windows_live` (src/stick.rs): Windows, needs a USB stick: EYECANSEE_STICK=<a folder of it>, TEMP on a disk inside
- `save_live_usbw_paste_on_a_stick` (src/transfer/on_stick.rs): needs a USB stick: EYECANSEE_STICK
- `save_live_recover` (src/loader.rs): leaves its files to look at: EYECANSEE_SAVE_OUT
- `save_live_trash_leftover` (src/loader.rs): uses the system trash (on Linux its own)
- `save_live_trash` (src/loader.rs): uses the system trash (on Linux its own)
- `save_live` (src/edit/save/tests.rs): files of your own: EYECANSEE_SAMPLES
- `select_and_copy_with_the_engine_live` (src/pdf_select_view_tests.rs): needs the PDF engine 1.2 and the private collection (#425), to select and copy the text in the whole app, a word broken by a hyphen, copying forbidden and a character past the basic plane: EYECANSEE_PDF_ENGINE, EYECANSEE_TEST_FILES
- `sftp_key_live` (src/sftp/tests/key_live.rs): needs a real SSH server: EYECANSEE_SFTP, EYECANSEE_SSH_KEY, EYECANSEE_SSH_DIR
- `sftp_key_refused_live` (src/sftp/tests/key_live.rs): needs a real SSH server: EYECANSEE_SFTP, EYECANSEE_SSH_KEY, EYECANSEE_SSH_DIR
- `shx_live` (src/cad_text.rs): SHX fonts of your own: EYECANSEE_SHX
- `shx_pen_steps_live` (src/cad.rs): drawings of your own: EYECANSEE_CAD
- `start_points` (src/still_reads.rs): a measure: libmpv, EYECANSEE_STILL_FILES and LD_PRELOAD=<the shim>
- `stall_then_answer_live` (src/mpv_player.rs): lasts more than 20 s
- `still_reads` (src/still_reads.rs): a measure: libmpv, EYECANSEE_STILL_FILES and LD_PRELOAD=<the shim>
- `stuck_stream_live` (src/mpv_player.rs): lasts more than 30 s and only prints
- `thumb_peak_live` (src/thumb_memory.rs): a measure: one file a process, EYECANSEE_PEAK_FILE, in --release
- `thumb_timing` (src/decode.rs): a measure: EYECANSEE_SAMPLES, in --release
- `real_files_written_again_live` (src/tiff_file/tests.rs): the private collection: EYECANSEE_TIFF_SAMPLES, in --release
- `tiff_size_live` (src/raw_meta.rs): the private collection: EYECANSEE_SAMPLES
- `turned_from_the_first_frame_live` (src/mpv_player.rs): a video of your own: EYECANSEE_VIDEO
- `ultra_hdr_edit_live` (src/ultrahdr.rs): phone photos of your own: EYECANSEE_SAMPLES
- `ultra_hdr_live` (src/ultrahdr.rs): phone photos of your own: EYECANSEE_SAMPLES
- `ultra_hdr_resized_live` (src/batch.rs): phone photos of the private collection: EYECANSEE_SAMPLES
- `ultra_hdr_saved_live` (src/convert.rs): phone photos of the private collection
- `vault_switch_live` (src/servers.rs): writes the configuration: only with a temporary XDG_CONFIG_HOME
- `video_live` (src/mpv.rs): needs libmpv and a video: EYECANSEE_VIDEO
- `volume_live` (src/mpv.rs): needs libmpv and a video: EYECANSEE_VIDEO

## The PDF engine (pdf-engine/), when it changes

Before a new archive of the add-on (tools/build-pdf-engine-linux.sh, tools/build-pdf-engine-windows.ps1), with the PDFium it ships. Run one: `cargo test --manifest-path pdf-engine/Cargo.toml <name> -- --ignored --nocapture`.

- `a_page_of_too_many_characters_has_no_text` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_password_to_open_is_said` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `aes_256_with_only_the_owners_password` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `boxes_are_in_the_page_as_drawn` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `characters_past_the_basic_plane` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `copy_forbidden_by_the_owner` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `fonts_not_in_the_pdf_are_drawn_the_same_behind_the_fence` (pdf-engine/src/fence_windows_tests.rs): Windows: the system's fonts, and one installed for this user only, behind the fence: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_USER_FONT
- `japanese_and_korean_not_in_the_pdf_are_drawn` (pdf-engine/src/fonts_windows_tests.rs): Windows without the optional Japanese and Korean fonts: the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `korean_not_in_the_pdf_is_drawn` (pdf-engine/src/fonts_linux_tests.rs): Linux with a Korean font, as Noto Sans CJK: the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `places_behind_the_fence` (pdf-engine/src/fence_windows_tests.rs): Windows: where the fence does not reach (exFAT disks, shared folders): EYECANSEE_FENCE_PLACES
- `pdfium_draws_the_pages` (pdf-engine/src/tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `text_and_search_through_pdfium` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `pdfium_draws_the_layers_chosen` (pdf-engine/src/layers_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `printing_and_copying_as_the_owner_says` (pdf-engine/src/text_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `pdfium_opens_a_locked_file_with_its_password` (pdf-engine/src/password_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_collection_s_locked_files_open_with_their_password` (pdf-engine/src/password_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `a_page_taken_out_is_not_in_the_bytes` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `bookmarks_forms_and_layers_stay` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `what_is_left_of_a_page_taken_out` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `pages_moved_keep_what_their_group_gave` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `pdfium_moves_a_turn_written_in_another_way` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_locked_file_stays_locked` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_new_file_with_one_page_wrong_is_refused` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `signatures_and_what_the_owner_allows` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_file_open_stays_as_it_was` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_new_file_comes_back` (pdf-engine/tests/engine.rs, engine_windows.rs): the engine's program with PDFium next to it: on Linux EYECANSEE_PDFIUM_DIR; on Windows EYECANSEE_PDF_ENGINE=<the engine's program, pdfium.dll next to it>
- `an_older_engine_does_not_know_a_new_file` (pdf-engine/tests/engine.rs): an engine before 1.5: EYECANSEE_PDF_ENGINE_OLD=<its program>
- `an_encrypted_file_can_be_read_written_anew` (pdf-engine/src/locked_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_new_file_that_cannot_be_read_is_refused` (pdf-engine/src/locked_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `odd_pages_of_an_encrypted_file_are_not_refused` (pdf-engine/src/locked_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_words_go_from_harder_files` (pdf-engine/src/words_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_words_that_stay_are_said` (pdf-engine/src/words_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_largest_file_is_written_in_time` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium and the private collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES
- `the_fields_of_a_page_taken_out_go` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_group_of_buttons_divided_is_written` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_signature_on_a_page_taken_out_goes` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_words_of_the_tags_go` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `what_cannot_be_taken_out_is_said` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_form_only_pdfium_reads_is_said` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_fields_of_a_broken_file_go` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_doubtful_file_is_made_again` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_page_only_hayro_opens_after_one_listed_twice` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_page_listed_twice_turns_once` (pdf-engine/src/rewrite_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_page_listed_twice_turns_once_with_its_text` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_text_is_where_it_was_read` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `the_rest_of_the_file_stays` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `an_encrypted_file_is_given_text` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `odd_files_and_odd_texts` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `what_a_page_has_is_said` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `a_word_already_there_is_not_written_again` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium: EYECANSEE_PDFIUM_DIR
- `japanese_and_chinese_are_found` (pdf-engine/src/ocr_tests.rs): the PDF engine with PDFium, and Tesseract: EYECANSEE_PDFIUM_DIR, EYECANSEE_TESSERACT=<its program>, EYECANSEE_TESSDATA=<the folder of eng.traineddata>
- `the_collection_without_a_page` (pdf-engine/src/forms_tests.rs): the PDF engine with PDFium and the private collection, or another folder of PDFs, each made without a page: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES; EYECANSEE_FORMS_OUT=<folder> keeps the new files that lost a field, for other programs to open

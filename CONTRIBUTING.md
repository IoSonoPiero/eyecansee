# Contributing

Bug reports and suggestions go in the [issues](https://github.com/IoSonoPiero/eyecansee/issues). Everything in the repository (code, comments, commits, tests, documentation) is in English.

## Adding a language

1. Copy `locales/en.ftl` to `locales/<code>.ftl` (`<code>` = the two-letter language code, e.g. `de`) and translate every message. Keep the ids and the `{ $variables }` as they are, and put the name of the language in its own language in `language-name`.
2. Copy the guide, `docs/help/en/`, to `docs/help/<code>/` and translate every page, `index.md` included. Keep the same files and the same structure: each page starts with its title (`# Title`) and has the same headings, at the same levels and in the same order, as the English page. `index.md` starts with the translated title of the contents page, has one `## <area>` per area and, under each, one line `- [<title>](<page>.md)` per page, in the English order, with each title exactly as the first line of its page. Write the names of buttons and menus as the translated interface shows them, also in the icons (`![Save](icon://save)`). Keep every `![…](../img/<name>.webp)` and every `<!-- shot: … -->` line where it is, translating only the text: the pages of every language name the same pictures. The pictures themselves are optional: without them the language shows the English ones of `docs/help/img/`. To give it its own, put them in `docs/help/img/<code>/` under the same names; they are taken by `tools/shots.sh` with `EYECANSEE_SHOTS_LANG=<code>` (see the top of that script), all of those that show words, the same ones the other languages have.
3. Add the language in the code:
   - `src/i18n.rs`: one line in `LANGS`, and the language in the list that the `languages_in_sync` test expects from `languages()`:
     ```rust
     ("<code>", include_str!("../locales/<code>.ftl")),
     ```
   - `src/help.rs`: one line in the `pages!` macro, which embeds the pages in the program:
     ```rust
     $(("<code>", $id, include_str!(concat!("../docs/help/<code>/", $id, ".md"))),)*
     ```
   - `src/help.rs`, only with pictures of its own: their names in `images!`, as `"<code>": […]`.
   - The tips at startup (`src/tips.rs`) need nothing more: their texts are the `tip-…` messages of `locales/<code>.ftl`, and without pictures of their own they show the English ones. With pictures of their own, in `docs/tips/<code>/` (taken the same way, with `EYECANSEE_SHOTS_TO=docs/tips`): their names in `pictures!`, as `"<code>": […]`.
   - `src/help_check.rs`: the language and the title of its contents page in `LANGS`, and the translated name of each area in `CONTRACT` (`names` gets one more entry).
4. Run `cargo test`. It checks that every language has the same message ids as English, and that the guide is consistent: every language has exactly the same pages, each page starts with its title and has the same headings as the English one, with nothing deeper than `###`; the contents page lists every page once, in the right areas and order, under its real title; links lead to existing pages (`<page>.md`, without `#` anchors), pictures to files in `docs/help/img/` (for the language, in `docs/help/img/<code>/`, or the English one), icons to icons the program has, and other links are `https://`; every page shows the same pictures and placeholders as the English one; every picture is shown by some page, and a picture of a language has an English one of the same name; the pages and pictures embedded in the program are exactly the files of the guide; and every F1 spot in the code (`"help:<page>"`) has its page in every language.
5. Try it: `EYECANSEE_LANG=<code> cargo run -- ~/Pictures`, and press F1.

English is the reference and the fallback: a message missing from a translation is shown in English, the guide is shown in English for a language that has no pages, and with the English pictures for a language that has none of its own.

## Environment variables

EyeCanSee has no command-line options (every argument is a path to open), so what changes its behaviour for a run is an environment variable. All of those the program reads:

| Variable | What it does |
|---|---|
| `EYECANSEE_LOG` | Where the diagnostic log goes: `1` to standard error, any other value the file it names. Set, it overrides the switch in Options > Diagnostics. |
| `EYECANSEE_LANG` | The language of the interface and the guide (`en`, `it`), over the one chosen in the Options and the system's. |
| `EYECANSEE_NO_GPU_3D` | Set (any value): 3D models are drawn by the processor, as on a computer without a usable graphics card. |
| `WGPU_POWER_PREF` | `low`: the integrated graphics card of a computer that has two, instead of the faster one. |
| `EYECANSEE_MULTI` | Any value but empty or `0`: this process runs on its own, neither handing its path to an EyeCanSee already open nor taking those of later starts. For tests with several windows; give each one its own settings, cache and log (`src/single.rs`). |
| `EYECANSEE_OCCT` | The path of a CAD engine program (`eyecansee-occt-engine`, `eyecansee-occt-engine.exe`) to use instead of the downloaded one, to try a build of it. |

Only in debug builds (`cargo build`, `cargo run`), to check the interface from a script:

| Variable | What it does |
|---|---|
| `EYECANSEE_SCREENSHOT` | Saves the window to this PNG file after 3 seconds, then closes it; the run does not hand its path to an EyeCanSee already open. |
| `EYECANSEE_SCREENSHOT_DELAY` | The seconds before that screenshot, instead of 3. |
| `EYECANSEE_HELP` | Opens the guide at the start: `<page>` on that page, `?<words>` on the first result of a search (`?<words>#<n>` on result n). |
| `EYECANSEE_NO_MPV` | Set: as on a computer without libmpv, to see the download of the video engine. |
| `EYECANSEE_FIRST_START_PAGE` | The page (from 1) the first-start window opens on. |
| `EYECANSEE_DEFAULT_PAGE` | Set: on Linux too, the first-start page and the Options button that make EyeCanSee the default app. |
| `EYECANSEE_DESKTOP_QUESTION` | Set: the question about the desktop icon at the start; `made`, `there`, `no` or `failed` show the first-start page after that answer. |

With the `shots` feature, the pictures of the guide and of the tips: `EYECANSEE_SHOTS_SCENE` (the scene to play) and `EYECANSEE_SHOTS_OUT` (where the pictures go), set by `tools/shots.sh`, which reads its own (`EYECANSEE_SHOTS_LANG`, `EYECANSEE_SHOTS_TO`, `EYECANSEE_SHOTS_FILES` and the others at the top of the script). At build time, `EYECANSEE_BUILT` is the date shown next to the version by the private test copy (`--features test-copy`), set by its scripts in `tools/test-copy/`.

The `#[ignore]` tests that need a phone, a server or files that are not in the repository read their own variables (`EYECANSEE_MTP`, `EYECANSEE_SFTP`, `EYECANSEE_SAMPLES` and others), written next to each test. Those that read `notes/test-files` need the developer's private collection and are left out on purpose: the public zips of the [`test-files` release](https://github.com/IoSonoPiero/eyecansee/releases/tag/test-files) hold other files.

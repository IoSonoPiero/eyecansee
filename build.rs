//! On Windows embeds the icon (File Explorer, Desktop, Start) and the version data taken from
//! `Cargo.toml` into the executable. On Linux the .desktop file points to the icon (`install-linux.sh`).
//! `assets/eyecansee.ico` is regenerated from the SVG with the test `decode::tests::make_ico`.
//! The private test copy (feature `test-copy`, `src/test_copy.rs`) has a red icon and is never
//! built on GitHub Actions, so it cannot end up in a release.

fn main() {
    println!("cargo:rerun-if-changed=assets/eyecansee.ico");
    println!("cargo:rerun-if-changed=assets/eyecansee-prova.ico");
    println!("cargo:rerun-if-env-changed=GITHUB_ACTIONS");
    let test_copy = std::env::var_os("CARGO_FEATURE_TEST_COPY").is_some();
    if test_copy && std::env::var_os("GITHUB_ACTIONS").is_some() {
        panic!("the test copy (feature test-copy) is never built on GitHub Actions");
    }
    delay_magick();
    imports_from_system();
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(if test_copy { "assets/eyecansee-prova.ico" } else { "assets/eyecansee.ico" });
        // Shown by "Open with", Default apps and in the file's properties: the package name is
        // lowercase. The test copy by its own name, as it registers itself (#325).
        res.set("FileDescription", if test_copy { "EyeCanSee prova" } else { "EyeCanSee" });
        res.set("ProductName", "EyeCanSee");
        res.compile().expect("Windows resources (icon)");
    }
}

/// On Windows ImageMagick is an add-on downloaded when needed (#389): the program is linked to its
/// two main libraries with delayed loading, so it starts without them; `magick_win` loads them
/// from the add-on's folder before the first call. Decided by the target (MSVC), not by the
/// system that builds.
fn delay_magick() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if windows && std::env::var_os("CARGO_FEATURE_MAGICK").is_some() {
        for dll in ["CORE_RL_MagickWand_.dll", "CORE_RL_MagickCore_.dll"] {
            println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
        }
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
}

/// On Windows the libraries the program is linked to at start are all Windows' own (System32):
/// the loader looks for them only there, never in the program's folder first, where another user
/// may have put a library of the same name (a folder outside Program Files). Windows 10 1607 and
/// later; older ones ignore it. Only the program, not the test executables. ImageMagick's two
/// libraries, linked with delayed loading, are already loaded by their full path from the
/// add-on's folder before the first call (`magick_win`).
fn imports_from_system() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") && std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if windows {
        // LOAD_LIBRARY_SEARCH_SYSTEM32
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}

use anyhow::{Context, Result, ensure};
use flate2::read::GzDecoder;
use std::{
    env, fs,
    path::{Component, Path, PathBuf},
    process::Command,
};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

const DESKTOP: &str = "desktop/crabforge.exe";

pub(super) fn launch() -> Result<()> {
    ensure!(
        !PAYLOAD.is_empty(),
        "This launcher was built without the desktop application."
    );
    let local = env::var_os("LOCALAPPDATA").context("Could not find the local AppData folder.")?;
    let cache = PathBuf::from(local).join("Crabforge").join("Portable");
    let folder = extract(&cache)?;
    let exe = folder.join(DESKTOP);
    Command::new(&exe)
        .args(env::args_os().skip(1))
        .current_dir(exe.parent().unwrap())
        .spawn()
        .context("Could not start Crabforge.")?;
    Ok(())
}

fn extract(cache: &Path) -> Result<PathBuf> {
    let destination = cache.join(DIGEST);
    if destination.join(DESKTOP).is_file() {
        return Ok(destination);
    }
    fs::create_dir_all(cache).context("Could not create the portable runtime folder.")?;
    let staging = tempfile::Builder::new()
        .prefix("extract-")
        .tempdir_in(cache)?;
    let mut archive = tar::Archive::new(GzDecoder::new(PAYLOAD));
    for entry in archive.entries()? {
        let mut entry = entry?;
        ensure!(
            entry.header().entry_type().is_file(),
            "Unexpected portable archive entry."
        );
        let path = entry.path()?;
        ensure!(
            path.components()
                .all(|part| matches!(part, Component::Normal(_))),
            "Invalid portable archive path."
        );
        let target = staging.path().join(path);
        fs::create_dir_all(target.parent().context("Missing archive parent folder.")?)?;
        let mut file = fs::File::create_new(&target)?;
        std::io::copy(&mut entry, &mut file)?;
    }
    ensure!(
        staging.path().join(DESKTOP).is_file(),
        "The portable archive is missing Crabforge."
    );
    if let Err(error) = fs::rename(staging.path(), &destination)
        && !destination.join(DESKTOP).is_file()
    {
        return Err(error).context("Could not activate the portable runtime.");
    }
    Ok(destination)
}

pub(super) fn show_error(message: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: isize, text: *const u16, caption: *const u16, flags: u32) -> i32;
    }
    let text: Vec<_> = message.encode_utf16().chain([0]).collect();
    let title: Vec<_> = "Crabforge".encode_utf16().chain([0]).collect();
    unsafe { MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10) };
}

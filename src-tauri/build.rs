use std::path::{Path, PathBuf};
use std::{env, fs};

fn main() {
    muck_files();
    tauri_build::build();
}

/// Puts the files Tabesh adds to Muck (see `scripts/build-muck.ps1`) inside the
/// program, as a list of paths and contents. Empty when they were not built.
fn muck_files() {
    let payload = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../mods/muck/payload");
    println!("cargo:rerun-if-changed={}", payload.display());
    let mut files = Vec::new();
    collect(&payload, &mut files);
    files.sort();
    let mut source = String::from("&[\n");
    for file in files {
        let relative = file.strip_prefix(&payload).unwrap().to_str().unwrap();
        let relative = relative.replace('\\', "/");
        source += &format!("    ({relative:?}, include_bytes!({file:?}) as &[u8]),\n");
    }
    source += "]\n";
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("muck_files.rs"), source).unwrap();
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("../../web/dist");
    let placeholder = manifest.join("embed");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("embedded-web");

    println!("cargo:rerun-if-changed={}", dist.display());
    println!("cargo:rerun-if-changed={}", placeholder.display());

    let _ = fs::remove_dir_all(&out);
    if dist.join("index.html").is_file() {
        copy_dir(&dist, &out);
    } else {
        copy_dir(&placeholder, &out);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create embed output dir");
    for entry in fs::read_dir(from).expect("read embed source dir") {
        let entry = entry.expect("embed dir entry");
        let dest = to.join(entry.file_name());
        let ty = entry.file_type().expect("embed file type");
        if ty.is_dir() {
            copy_dir(&entry.path(), &dest);
        } else if ty.is_file() {
            fs::copy(entry.path(), dest).expect("copy embed file");
        }
    }
}

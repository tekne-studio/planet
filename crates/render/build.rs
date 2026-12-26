//! The shaders as a client carries them: their words without what is written
//! for a reader, its comments and its margins, which would go down the wire
//! to every one. A line stays the line it was, so an error points at it.

use std::path::Path;
use std::{env, fs};

fn main() {
    let from = Path::new("src/shaders");
    println!("cargo::rerun-if-changed={}", from.display());
    let into = env::var("OUT_DIR").expect("cargo names it");
    for file in fs::read_dir(from).expect("the shaders") {
        let path = file.expect("a shader").path();
        let text = fs::read_to_string(&path).expect("a shader's text");
        let bare: String = text
            .lines()
            .map(|line| {
                line.split_once("//")
                    .map_or(line, |(words, _)| words)
                    .trim()
            })
            .flat_map(|line| [line, "\n"])
            .collect();
        let name = path.file_name().expect("a file");
        fs::write(Path::new(&into).join(name), bare).expect("a shader written");
    }
}

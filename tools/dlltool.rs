// Minimal x86_64 adapter for Rust's bundled LLD when GNU as is unavailable.
use std::{env, fs, process::Command};

fn main() {
    let args: Vec<_> = env::args().collect();
    let arg = |key| &args[args.iter().position(|a| a == key).unwrap() + 1];
    assert_eq!(arg("-m"), "i386:x86-64");
    let def = arg("-d");
    let input = fs::read_to_string(def).unwrap();
    if !input.trim_start().starts_with("LIBRARY") {
        fs::write(def, format!("LIBRARY \"{}\"\n{}", arg("-D"), input)).unwrap();
    }
    let status = Command::new("rust-lld.exe")
        .args(["-flavor", "link", "/lib", "/machine:x64"])
        .arg(format!("/def:{def}"))
        .arg(format!("/out:{}", arg("-l")))
        .status()
        .unwrap();
    std::process::exit(status.code().unwrap_or(1));
}

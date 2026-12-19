fn main() {
    // payload.zip must sit next to Cargo.toml before building
    println!("cargo:rerun-if-changed=payload.zip");
}

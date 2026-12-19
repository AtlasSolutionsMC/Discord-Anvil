fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("FileDescription", "Discord Phoenix Anvil Launcher");
        res.set("ProductName", "Discord-Anvil");
        res.compile().expect("failed to embed icon");
    }
}

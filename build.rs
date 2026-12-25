fn main() {
    println!("cargo:rerun-if-changed=assets/glide.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/glide.ico");
        res.set("ProductName", "Glide");
        res.set("FileDescription", "Glide - fast file explorer and settings hub");
        res.compile().expect("failed to embed Windows resources");
    }
}

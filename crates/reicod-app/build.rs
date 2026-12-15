fn main() {
    // gpui loads the window icon from resource id 1
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("../../assets/icon.ico", "1");
        res.set("ProductName", "ReiCod");
        res.set("FileDescription", "ReiCod");
        res.compile().expect("failed to embed the icon");
    }
}

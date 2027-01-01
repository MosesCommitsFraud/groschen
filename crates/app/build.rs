// Windows: the icon and the version in groschen.exe, for the taskbar, Explorer and shortcuts.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("ProductName", "Groschen");
        res.set("FileDescription", "Groschen");
        res.set("CompanyName", "Groschen");
        res.set("InternalName", "Groschen");
        res.set("OriginalFilename", "Groschen.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon not embedded: {e}");
        }
    }
}

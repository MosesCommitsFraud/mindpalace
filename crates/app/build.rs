// Windows: embeds the app icon and version info into mindpalace.exe (taskbar, Explorer, shortcuts).
fn main() {
    println!("cargo:rerun-if-changed=../../build/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../build/icon.ico");
        res.set("ProductName", "Mindpalace");
        res.set("FileDescription", "Mindpalace");
        res.set("CompanyName", "Mindpalace");
        res.set("InternalName", "Mindpalace");
        res.set("OriginalFilename", "Mindpalace.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icon nicht eingebettet: {e}");
        }
    }
}

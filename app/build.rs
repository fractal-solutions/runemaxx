fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/maxx-icon.ico");
        res.set("ProductName", "Maxx");
        res.set("FileDescription", "Maxx coding agent");
        if let Err(e) = res.compile() {
            eprintln!("winresource failed: {e}");
        }
    }
}

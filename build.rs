fn main() {
    println!("cargo:rerun-if-changed=assets/gamehours.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/gamehours.ico");
        res.set("ProductName", "Game Hours");
        res.set(
            "FileDescription",
            "Game Hours - automatic gaming hours tracker",
        );
        res.set("CompanyName", "Game Hours");
        res.set("LegalCopyright", "Copyright (c) Parth Soni");
        res.set("OriginalFilename", "gamehours.exe");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed: {err}");
        }
    }
}

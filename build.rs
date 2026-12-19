fn main() {
    println!("cargo:rerun-if-changed=assets/gamehours.ico");
    println!("cargo:rerun-if-changed=assets/icon-256.png");
    println!("cargo:rerun-if-env-changed=GAMEHOURS_BUILD_NUMBER");
    if let Ok(build) = std::env::var("GAMEHOURS_BUILD_NUMBER") {
        let build = build.trim();
        if !build.is_empty() {
            println!("cargo:rustc-env=GAMEHOURS_BUILD_NUMBER={build}");
        }
    }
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

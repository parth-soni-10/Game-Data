fn main() {
    println!("cargo:rerun-if-changed=assets/gamehours.ico");
    println!("cargo:rerun-if-changed=assets/icon-256.png");
    println!("cargo:rerun-if-changed=assets/gamehours.manifest");
    println!("cargo:rerun-if-env-changed=GAMEHOURS_BUILD_NUMBER");
    let build = std::env::var("GAMEHOURS_BUILD_NUMBER")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if let Some(build) = &build {
        println!("cargo:rustc-env=GAMEHOURS_BUILD_NUMBER={build}");
    }
    #[cfg(windows)]
    {
        // Put the release build number in the exe version info as well as in
        // the update check. Without it every release says only "2.7.0", so
        // tools and heuristic scanners cannot tell two builds apart.
        let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let build_number = build.as_deref().and_then(|value| value.parse::<u64>().ok());
        let version_text = match build_number {
            Some(number) => format!("{version}.{number}"),
            None => version.clone(),
        };
        let mut parts = version
            .split('.')
            .map(|part| part.parse::<u64>().unwrap_or(0));
        let major = parts.next().unwrap_or(0) & 0xffff;
        let minor = parts.next().unwrap_or(0) & 0xffff;
        let patch = parts.next().unwrap_or(0) & 0xffff;
        let build_word = build_number.unwrap_or(0) & 0xffff;
        let numeric_version = (major << 48) | (minor << 32) | (patch << 16) | build_word;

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
        res.set("FileVersion", &version_text);
        res.set("ProductVersion", &version_text);
        res.set_version_info(winresource::VersionInfo::FILEVERSION, numeric_version);
        res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, numeric_version);
        // State plainly that the app runs with the user's own rights and does
        // not request elevation. Windows otherwise assumes legacy behavior.
        res.set_manifest_file("assets/gamehours.manifest");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed: {err}");
        }
    }
}

#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/OptiTech.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=frontend/index.html");
    println!("cargo:rerun-if-changed=frontend/style.css");
    println!("cargo:rerun-if-changed=frontend/app.js");
    println!("cargo:rerun-if-changed=frontend/pages_main.js");
    println!("cargo:rerun-if-changed=frontend/pages_extra.js");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/OptiTech.ico");
    res.set_manifest_file("app.manifest");
    res.set("ProductName", "OptiTech");
    res.set(
        "FileDescription",
        "Optimisation de Windows, TV, Android et création de clés bootables",
    );
    res.set("OriginalFilename", "OptiTech.exe");
    res.set("InternalName", "OptiTech");
    // Explicit 4-part FileVersion / ProductVersion = 26.12.3.0
    let ver_u64: u64 = (26u64 << 48) | (12u64 << 32) | (3u64 << 16);
    res.set_version_info(winresource::VersionInfo::FILEVERSION, ver_u64);
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, ver_u64);
    res.set("FileVersion", "26.12.3.0");
    res.set("ProductVersion", "26.12.3");

    if let Err(e) = res.compile() {
        eprintln!("winresource error: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    println!("cargo:rerun-if-changed=frontend/index.html");
    println!("cargo:rerun-if-changed=frontend/style.css");
    println!("cargo:rerun-if-changed=frontend/app.js");
    println!("cargo:rerun-if-changed=frontend/pages_main.js");
    println!("cargo:rerun-if-changed=frontend/pages_extra.js");
}

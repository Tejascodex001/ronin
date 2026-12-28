fn main() {
    println!("cargo:rerun-if-changed=ronin.manifest");
    println!("cargo:rerun-if-changed=ronin.ico");
    // Some kinds of Windows come without the parts for video. Asked for at the start, they would keep Ronin from opening at all.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-lib=delayimp");
        println!("cargo:rustc-link-arg=/DELAYLOAD:mfplat.dll");
        println!("cargo:rustc-link-arg=/DELAYLOAD:mfreadwrite.dll");
    }
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("ronin.ico")
        .set_manifest_file("ronin.manifest")
        .compile()
        .expect("Windows resources");
}

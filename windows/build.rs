fn main() {
    println!("cargo:rerun-if-changed=ronin.manifest");
    println!("cargo:rerun-if-changed=ronin.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("ronin.ico")
        .set_manifest_file("ronin.manifest")
        .compile()
        .expect("Windows resources");
}

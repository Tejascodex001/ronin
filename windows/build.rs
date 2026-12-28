fn main() {
    // Reader.java is built once for both desktops. No Android toolchain needed here.
    println!("cargo:rerun-if-changed=../app/Sources/Phone.swift");
    let source = std::fs::read_to_string("../app/Sources/Phone.swift").unwrap();
    let dex = source.split_once("static let reader = \"").unwrap().1.split('"').next().unwrap();
    std::fs::write(std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("reader.txt"), dex).unwrap();
    println!("cargo:rerun-if-changed=../app/packs/blender.md");
    let pack = std::fs::read_to_string("../app/packs/blender.md").unwrap();
    let about = pack.split_once("# blender").unwrap().1.trim();
    std::fs::write(std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("blender.txt"), about).unwrap();
    println!("cargo:rerun-if-changed=ronin.manifest");
    println!("cargo:rerun-if-changed=ronin.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("ronin.ico")
        .set_manifest_file("ronin.manifest")
        .compile()
        .expect("Windows resources");
}

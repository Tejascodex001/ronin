#[cfg(windows)]
mod probe;

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--probe") {
        std::process::exit(match probe::run() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("probe failed: {e}");
                1
            }
        });
    }
    println!("Ronin for Windows {}", env!("CARGO_PKG_VERSION"));
}
#[cfg(windows)]
mod win;
mod desk;

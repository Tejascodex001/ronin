#![allow(dead_code)]
mod address;
mod config;
mod desk;
mod engine;
mod guard;
mod outside;
mod paths;
#[cfg(windows)]
mod probe;
mod quirks;
mod repair;
mod talk;
mod text;
mod tools;
#[cfg(windows)]
mod win;
mod wire;

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--bench") {
        std::process::exit(match probe::bench() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        });
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--panel-demo") {
        std::process::exit(if panel::demo().is_ok() { 0 } else { 1 });
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--fixture") {
        std::process::exit(if unsafe { probe::fixture() }.is_ok() {
            0
        } else {
            1
        });
    }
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
mod panel;

#![allow(dead_code)]
// No black window beside the panel. What the tests print still arrives, because they read it through a pipe.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod android;
mod blender;
mod reader;
mod address;
mod art;
mod brain;
mod check;
mod cli;
mod commands;
mod config;
mod day;
mod desk;
mod ear;
mod engine;
mod everyday;
mod eyes;
mod helper;
mod fake;
mod fetch;
mod files;
mod film;
mod recorder;
mod glass;
mod ics;
mod index;
mod guard;
mod hidden;
mod learn;
mod lend;
mod links;
mod local;
mod login;
mod making;
mod near;
mod notes;
mod numbers;
mod office;
mod outlook;
mod outside;
mod overdrive;
mod papers;
mod pages;
mod paths;
mod pc;
#[cfg_attr(not(windows), allow(dead_code))]
mod phone;
mod plan;
mod player;
#[cfg(windows)]
mod probe;
mod programs;
mod quick;
mod quirks;
mod repair;
mod research;
mod said;
mod screen;
mod served;
mod sense;
mod sight;
mod servers;
mod side;
mod sound;
mod switch;
mod tabs;
mod t3;
mod talk;
mod terminal;
mod terms;
mod text;
mod tools;
mod trail;
mod twice;
mod web;
mod update;
#[cfg(windows)]
mod win;
mod wire;
mod work;

fn main() {
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--voice-host") {
        std::process::exit(win::sherpa::serve().is_err() as i32);
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--mcp") {
        if lend::pipe(&win::WinShell::new()).is_err() {
            eprintln!("Open Ronin and turn on Other agents in Settings.");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("--read-paper") {
        std::process::exit(papers::child(&[]));
    }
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
        std::process::exit(match panel::demo() {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("panel demo: {e}");
                1
            }
        });
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--painted") {
        std::process::exit(unsafe { probe::painted() }.is_err() as i32);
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
    if cli::run() {
        return;
    }
    #[cfg(windows)]
    if let (Some("--after"), Some(pid), Ok(exe)) = (std::env::args().nth(1).as_deref(), std::env::args().nth(2), std::env::current_exe()) {
        update::after(&exe, pid.parse().unwrap_or(0));
    }
    #[cfg(windows)]
    if std::env::args().skip(1).all(|a| a == "--hidden") || matches!(std::env::args().nth(1).as_deref(), Some("--about" | "--after")) {
        let went = engine::start(std::sync::Arc::new(win::WinShell::new()), std::sync::Arc::new(|stop| Ok(Box::new(win::WinDesk::new(stop.clone()))))).and_then(panel::run);
        std::process::exit(went.is_err() as i32);
    }
    println!("Ronin for Windows {}", env!("CARGO_PKG_VERSION"));
}

#[cfg(windows)]
mod panel;

mod voice;
mod owner;
#[cfg(all(test, not(windows)))]
#[path = "panel/words.rs"]
mod words;

#[cfg(any(test, kani))]
mod proofs;
#[cfg(test)]
mod random;

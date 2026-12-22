//! Winziger Helfer fuer Fenster von Programmen mit Adminrechten.
//!
//! Windows laesst normale Programme solche Fenster nicht anfassen. Dieser Helfer
//! hat dafuer die Erlaubnis "UIAccess" und kann bewusst nur zwei Dinge: ein
//! Fenster zentrieren oder auf einen Teil des Bildschirms bringen. Danach endet er.
//!
//! Aufruf: `husch-fenster.exe <Fensternummer> center|<50 bis 100>`
#![windows_subsystem = "windows"]

#[path = "../window.rs"]
#[allow(dead_code)]
mod window;

use windows::Win32::Foundation::HWND;

fn run() -> Option<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [h, fit] = args.as_slice() else { return None };
    let fit = window::Fit::parse(fit)?;
    let h = HWND(h.parse::<isize>().ok()? as _);
    // Taskleiste, Desktop und Aehnliches bleiben auch hier tabu.
    if !window::suitable(h) {
        return None;
    }
    window::apply(h, fit).ok()
}

fn main() {
    std::process::exit(if run().is_some() { 0 } else { 1 });
}

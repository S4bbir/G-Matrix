#![windows_subsystem = "windows"]
//! GMatrix: a control centre for ASUS gaming laptops.
mod icon;
mod ui;

use eframe::egui::{IconData, ViewportBuilder};
use gmatrix::system::Start;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if args.first().is_some_and(|a| a == "--admin") {
        std::process::exit(!gmatrix::admin::run(&args[1..]) as i32);
    }
    if has("--overlay") {
        return ui::overlay::run(args.iter().find_map(|a| a.strip_prefix("--fps=")?.parse().ok()));
    }
    let read_only = has("--read-only");
    if let Some(old) = args.iter().find_map(|a| a.strip_prefix("--after=")?.parse().ok()) {
        gmatrix::release::take_over(old);
    }
    let mut calls = None;
    if !read_only {
        match gmatrix::system::claim_single_instance(has("--tray")) {
            Start::First(c) => calls = Some(c),
            Start::Elsewhere => return Ok(()),
            Start::NoAnswer => {
                rfd::MessageDialog::new()
                    .set_title("GMatrix")
                    .set_description("Another version of GMatrix is running. Right-click its icon next to the clock, choose Quit, then open this one again.")
                    .show();
                return Ok(());
            }
        }
        gmatrix::config::Config::adopt_old_folder();
        gmatrix::system::adopt_old_start();
        // A build made for development must not take the place of the real one.
        if !cfg!(debug_assertions) {
            gmatrix::system::follow_this_file();
        }
    }
    let page = args.iter().find_map(|a| ui::start_page(a.strip_prefix("--page=")?)).unwrap_or(ui::HOME);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("GMatrix")
            .with_inner_size([1280.0, 764.0])
            .with_min_inner_size([1000.0, 600.0])
            .with_visible(!has("--tray"))
            .with_icon(IconData { rgba: icon::rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    let result = eframe::run_native("GMatrix", options, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, read_only, calls, has("--tray"), page)))));
    if let Err(e) = &result {
        // Without this the program would just vanish.
        rfd::MessageDialog::new()
            .set_title("GMatrix could not open")
            .set_description(format!("{e}\n\nUpdate the graphics driver from ASUS's support page for this laptop, then try again."))
            .show();
    }
    result
}

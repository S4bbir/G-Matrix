//! G-Matrix: hardware service and models shared by the app and the command line tool.
pub mod acpi;
pub mod admin;
pub mod art;
pub mod audio;
pub mod boost;
pub mod aura;
pub mod config;
pub mod display;
pub mod events;
pub mod fans;
pub mod firmware_light;
pub mod gpu;
pub mod hid;
pub mod input;
pub mod lamps;
pub mod laptop;
pub mod library;
pub mod painter;
pub mod processes;
pub mod sensors;
pub mod service;
pub mod spectrum;
pub mod system;
pub mod tuning;
pub mod visual;
pub mod windows_power;

/// Every fallible hardware call reports a sentence that can be shown to the user.
pub type Result<T> = std::result::Result<T, String>;

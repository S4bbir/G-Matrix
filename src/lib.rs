//! GMatrix: hardware service and models shared by the app and the command line tool.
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
pub mod fps;
pub mod gear;
pub mod gpu;
pub mod graphics_memory;
pub mod hid;
pub mod input;
pub mod install;
pub mod lamps;
pub mod laptop;
pub mod library;
pub mod overlay;
pub mod painter;
pub mod processes;
pub mod release;
pub mod sensors;
pub mod service;
pub mod spectrum;
pub mod system;
pub mod updates;
pub mod tuning;
pub mod visual;
pub mod windows_power;

/// Every fallible hardware call reports a sentence that can be shown to the user.
pub type Result<T> = std::result::Result<T, String>;

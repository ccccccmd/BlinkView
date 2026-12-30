#![windows_subsystem = "windows"]
mod album;
mod app;
mod cache;
mod codec;
mod geometry;
mod header;
mod jobs;
mod jpeg;
mod language;
mod layout;
mod metrics;
mod on_demand;
mod paint;
mod pixels;
mod raster;
mod shell;
#[cfg(test)]
mod validation;
mod webp;
mod window;

fn main() {
    let start = metrics::tick();
    let mut args = std::env::args_os().skip(1).peekable();
    language::init(&mut args);
    let files = args
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .map(|p| std::path::absolute(&p).unwrap_or(p))
        .collect();
    let exit = window::run(files, start);
    std::process::exit(exit)
}

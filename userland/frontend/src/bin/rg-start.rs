//! The first program of all, on a handheld with a film for the start: see `rg_front::start`.

fn main() {
    #[cfg(target_os = "linux")]
    rg_front::start::run();
}

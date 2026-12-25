//! Firmware settings come from the environment or a gitignored `.env`; see
//! `miniframework_build::Settings`. Values are never printed.
use miniframework_build::{bundled_web, certificate, firmware, Settings};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    certificate("PARTY", "party");
    bundled_web();

    // Settings are compiled into firmware only; the desktop server reads its
    // own at run time.
    if !firmware() {
        return;
    }
    #[cfg(feature = "esp32")]
    embuild::espidf::sysenv::output();
    let mut settings = Settings::load("../../.env");
    settings.board("PARTY");
}

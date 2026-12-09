// Skjul konsollvinduet i release-bygg på Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    privat_desktop_lib::run()
}

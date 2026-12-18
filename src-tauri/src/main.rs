// Skjul konsollvinduet i release-bygg på Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Brave starter Artex som bro for YouTube Music-utvidelsen (native messaging): bare videresend.
    if privat_desktop_lib::native_host_requested() {
        return privat_desktop_lib::native_host();
    }
    privat_desktop_lib::run()
}

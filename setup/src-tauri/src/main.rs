#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    fluxtun_setup_lib::prepare();
    fluxtun_setup_lib::run();
}

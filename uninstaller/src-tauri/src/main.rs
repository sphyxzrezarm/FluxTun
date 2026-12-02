#![windows_subsystem = "windows"]

fn main() {
    let target = fluxtun_uninstall_lib::prepare();
    fluxtun_uninstall_lib::run(target);
}

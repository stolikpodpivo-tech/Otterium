// A GUI app: never open a console (cmd) window, in debug builds too.
#![windows_subsystem = "windows"]

fn main() {
    otterium_lib::run()
}

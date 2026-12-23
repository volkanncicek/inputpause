/// Gives the exe its icon and version details, which Windows shows in Explorer and on the taskbar.
fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new().set_icon("assets/icon.ico").compile()
}

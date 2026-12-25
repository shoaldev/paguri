//! Gives the program for Windows its icon and version.

fn main() {
    println!("cargo::rerun-if-changed=../../assets/windows/paguri.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("../../assets/windows/paguri.ico")
        .compile()
        .expect("the resources of the program");
}

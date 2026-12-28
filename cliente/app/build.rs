//! El icono y los datos que Windows enseña en las propiedades del programa.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=icono/icono.ico");
    winresource::WindowsResource::new()
        .set_icon("icono/icono.ico")
        .set("ProductName", "PdP HaxApp")
        .set("FileDescription", "PdP HaxApp")
        .set("InternalName", "PdP HaxApp")
        .set("OriginalFilename", "PdP HaxApp.exe")
        .set("CompanyName", "Luih")
        .set("LegalCopyright", "Cliente no oficial. Sin relación con HaxBall")
        .compile()
}

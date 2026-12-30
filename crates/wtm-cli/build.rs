//! Embeds the BRS WTM icon and version information in the executable.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/brswtm.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/brswtm.ico")
        .set("ProductName", "BRS WTM")
        .set("FileDescription", "BRS WTM command-line task manager")
        .set("CompanyName", "Criado por Ti-BrunoSaraiva @BRSinformatica")
        .set(
            "LegalCopyright",
            "MIT licensed. See LICENSE for copyright notices. Criado por Ti-BrunoSaraiva @BRSinformatica.",
        );
    res.compile().expect("embedding the Windows resources");
}

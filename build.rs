fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winres::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("CompanyName", "Kazenji Company")
        .set("ProductName", "KAZE")
        .set("FileDescription", "KAZE")
        .set("OriginalFilename", "kaze.exe")
        .set("InternalName", "KAZE")
        .set("Comments", "Let your ideas flow like the wind.")
        .compile()
        .unwrap();
}

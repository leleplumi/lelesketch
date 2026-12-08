fn main() {
    println!("cargo:rerun-if-changed=../lelesketch-app/assets/icon.ico");
    println!("cargo:rerun-if-changed=payload/lelesketch.exe.gz");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../lelesketch-app/assets/icon.ico");
        if let Err(err) = res.compile() {
            println!("cargo:warning=Failed to embed Windows installer icon: {err}");
        }
    }
}

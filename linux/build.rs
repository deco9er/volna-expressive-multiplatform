fn main() {
    println!("cargo:rustc-env=APP_NAME=Волна Expensive");
    slint_build::compile_with_config(
        "../android/ui/app.slint",
        slint_build::CompilerConfiguration::new().embed_resources(slint_build::EmbedResourcesKind::EmbedFiles),
    ).unwrap();
}

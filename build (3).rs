fn main() {
    // No JS-callable commands: only our own Rust code talks to the Kotlin side.
    tauri_plugin::Builder::new(&[])
        .android_path("android")
        .build();
}

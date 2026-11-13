fn main() {
    // Tauri embeds bundle icons into the binary via generate_context!, but
    // Cargo does not track those files; without this, replacing icons/
    // would not trigger a rebuild and dev mode would keep the old icon.
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=tauri.conf.json");
    tauri_build::build()
}

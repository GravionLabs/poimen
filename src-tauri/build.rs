fn main() {
    // The channel and the update source are read with `option_env!`; cargo does not know that.
    println!("cargo:rerun-if-env-changed=POIMEN_CHANNEL");
    println!("cargo:rerun-if-env-changed=POIMEN_UPDATES");
    tauri_build::build()
}

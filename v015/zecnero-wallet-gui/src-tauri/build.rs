fn main() {
    println!("cargo:rerun-if-env-changed=ZECMAIL_NODE_BIN");
    println!("cargo:rerun-if-env-changed=ZECMAIL_NODE_SHA256");
    if let Ok(path) = std::env::var("ZECMAIL_NODE_BIN") {
        println!("cargo:rerun-if-changed={path}");
    }
    tauri_build::build()
}

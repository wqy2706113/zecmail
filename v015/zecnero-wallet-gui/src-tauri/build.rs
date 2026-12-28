fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        let path = "gen/android/app/phone-engine.sha256";
        println!("cargo:rerun-if-changed={path}");
        if let Ok(value) = std::fs::read_to_string(path) {
            let hash = value.trim();
            assert!(hash.len()==64 && hash.bytes().all(|x| x.is_ascii_hexdigit()));
            println!("cargo:rustc-env=ZECMAIL_ANDROID_MINER_SHA256={hash}");
        }
    }
    println!("cargo:rerun-if-env-changed=ZECMAIL_NODE_BIN");
    println!("cargo:rerun-if-env-changed=ZECMAIL_NODE_SHA256");
    if let Ok(path) = std::env::var("ZECMAIL_NODE_BIN") {
        println!("cargo:rerun-if-changed={path}");
    }
    tauri_build::build()
}

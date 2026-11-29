use std::{env, fs, path::PathBuf};

fn main() {
    const PAYLOAD: &str = "CRABFORGE_PORTABLE_PAYLOAD";
    const DIGEST: &str = "CRABFORGE_PORTABLE_SHA256";
    println!("cargo:rerun-if-env-changed={PAYLOAD}");
    println!("cargo:rerun-if-env-changed={DIGEST}");
    let generated = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("payload.rs");
    let source = match env::var_os(PAYLOAD) {
        Some(path) => {
            let path = PathBuf::from(path).canonicalize().expect("Windows payload");
            println!("cargo:rerun-if-changed={}", path.display());
            let digest = env::var(DIGEST).expect("Windows payload SHA-256");
            assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
            format!(
                "const DIGEST: &str = {digest:?};\nconst PAYLOAD: &[u8] = include_bytes!({path:?});\n"
            )
        }
        None => "const DIGEST: &str = \"\";\nconst PAYLOAD: &[u8] = &[];\n".to_owned(),
    };
    fs::write(generated, source).expect("generate Windows payload descriptor");
}

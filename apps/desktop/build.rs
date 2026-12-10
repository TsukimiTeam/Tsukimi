use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=TSUKIMI_DESKTOP_UPDATE_FEED");
    println!("cargo:rerun-if-env-changed=TSUKIMI_DESKTOP_UPDATE_PUBLIC_KEY");
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../frontend/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    println!("cargo:rerun-if-changed=brand");
    assert!(
        dist.join("index.html").is_file(),
        "Build the Vue frontend with `pnpm build` first"
    );
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "api_request",
            "remote_host_request",
            "desktop_request",
        ]),
    ))
    .expect("build desktop resources");
}

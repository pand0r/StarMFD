//! 1. Message types for the web client: the SDK's proto crate pulls in tonic's transport (socket2),
//!    which cannot build for wasm, so the same schema (copied from the SDK into proto/) is compiled
//!    with plain prost. Native builds compile it too, for the drift test against the SDK types.
//! 2. The built web client (dist/, from `trunk build --release`) as a table of embedded files.
//! 3. On Windows the app icon as exe resource (Explorer, taskbar, shortcuts).

use std::fmt::Write;
use std::path::Path;

fn main() {
    let protos = ["proto/sc/game/telemetry/v1/api.proto", "proto/sc/game/telemetry/v1/types.proto"];
    for p in protos {
        println!("cargo:rerun-if-changed={p}");
    }
    prost_build::compile_protos(&protos, &["proto"]).expect("compile proto/ (is protoc installed?)");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/app/StarMFD.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/app/StarMFD.ico")
            .compile()
            .expect("embed exe icon (needs the Windows SDK resource compiler)");
    }

    println!("cargo:rerun-if-changed=dist");
    let out = std::env::var("OUT_DIR").unwrap();
    let mut table = String::from("&[\n");
    // the web client itself never embeds dist/
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        let dist = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("dist");
        for entry in std::fs::read_dir(&dist).into_iter().flatten().flatten() {
            let path = entry.path();
            if !path.is_file() || entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let mime = match path.extension().and_then(|e| e.to_str()) {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("wasm") => "application/wasm",
                Some("css") => "text/css",
                Some("webmanifest") => "application/manifest+json",
                Some("png") => "image/png",
                Some("svg") => "image/svg+xml",
                _ => "application/octet-stream",
            };
            writeln!(table, "    ({name:?}, include_bytes!({:?}), {mime:?}),", path.display().to_string()).unwrap();
        }
    }
    table.push(']');
    std::fs::write(Path::new(&out).join("web_files.rs"), table).unwrap();
}

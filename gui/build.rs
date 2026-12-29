fn main() {
    // l'interface compilée est intégrée au binaire : recompiler quand elle change
    println!("cargo:rerun-if-changed=ui/dist");
    if !std::path::Path::new("ui/dist/index.html").exists() {
        println!(
            "cargo::error=interface non compilée : lancer « npm ci && npm run build » dans rust/gui/ui"
        );
        return;
    }
    tauri_build::build()
}

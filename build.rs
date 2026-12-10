// No Windows, embute a DLL de miniaturas no SpyMesh.exe quando o CI informa
// onde ela foi compilada (variável SPYMESH_THUMBS_DLL). Assim o app registra
// as miniaturas do Explorer sozinho, sem depender do instalador.
fn main() {
    embed_windows_icon();
    println!("cargo::rustc-check-cfg=cfg(has_thumbs_dll)");
    println!("cargo::rerun-if-env-changed=SPYMESH_THUMBS_DLL");
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if let (true, Ok(path)) = (target_windows, std::env::var("SPYMESH_THUMBS_DLL")) {
        println!("cargo::rerun-if-changed={path}");
        let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("spymesh_thumbs.dll");
        std::fs::copy(&path, &out).expect("SPYMESH_THUMBS_DLL aponta para um arquivo inexistente");
        println!("cargo::rustc-cfg=has_thumbs_dll");
    }
}

/// Ícone do SpyMesh.exe (Explorer, barra de tarefas, atalhos). Só quando o próprio
/// build roda no Windows, onde há o compilador de recursos; a verificação cruzada
/// feita no Mac segue sem ícone.
fn embed_windows_icon() {
    println!("cargo::rerun-if-changed=assets/icon.ico");
    let target_windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if target_windows && cfg!(windows) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "SpyMesh");
        res.set("CompanyName", "SpyMesh");
        res.set("LegalCopyright", "Copyright (c) 2026 SpyMesh contributors");
        res.set("FileDescription", "SpyMesh — visualizador 3D");
        res.compile().expect("falha ao embutir o ícone no executável");
    }
}

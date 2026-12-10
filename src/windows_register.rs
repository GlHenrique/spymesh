//! Integração com o Explorer para o usuário atual (STL, OBJ, 3MF): miniaturas e o
//! item "Abrir no SpyMesh" do menu do botão direito.
//!
//! A DLL vem embutida no executável (veja build.rs). Na primeira execução ela é
//! gravada em %LOCALAPPDATA%\SpyMesh e registrada em HKCU, sem pedir administrador.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR};

/// Mesmo CLSID de crates/spymesh-windows.
const CLSID: &str = "{71CF5FB2-C1E0-46DF-986A-C1171C6C043F}";
/// Categoria "thumbnail provider" do shell.
const THUMBNAIL_SHELLEX: &str = "{e357fccd-a995-4576-b01f-234630154e96}";
const EXTENSIONS: [&str; 3] = [".stl", ".obj", ".3mf"];
/// Verbo do menu de contexto. SystemFileAssociations vale qualquer que seja o app
/// padrão da extensão (Bambu Studio, Orca, 3D Viewer…). O instalador grava a mesma
/// chave (Cargo.toml, nsis.preinstall-section); a de HKCU tem prioridade.
const CONTEXT_MENU_KEY: &str = r"Software\Classes\SystemFileAssociations\{ext}\shell\SpyMesh";
const CONTEXT_MENU_LABEL: &str = "Abrir no SpyMesh";

fn context_menu_key(ext: &str) -> String {
    CONTEXT_MENU_KEY.replace("{ext}", ext)
}

#[cfg(has_thumbs_dll)]
static DLL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/spymesh_thumbs.dll"));

/// Chamado ao abrir o app. Silencioso: se falhar, o app funciona igual.
pub fn ensure_registered() {
    if let Err(e) = register_context_menu() {
        eprintln!("SpyMesh: não foi possível registrar o menu de contexto: {e}");
    }
    #[cfg(has_thumbs_dll)]
    if let Err(e) = install() {
        eprintln!("SpyMesh: não foi possível registrar as miniaturas: {e}");
    }
}

#[cfg(has_thumbs_dll)]
fn install() -> Result<(), String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA indefinido")?;
    let dir = std::path::Path::new(&base).join("SpyMesh");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    // Nome com versão + hash: uma DLL antiga pode estar em uso pelo Explorer.
    let hash = DLL.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let name = format!("spymesh_thumbs-{}-{hash:016x}.dll", env!("CARGO_PKG_VERSION"));
    let dll_path = dir.join(&name);
    if !dll_path.exists() {
        std::fs::write(&dll_path, DLL).map_err(|e| e.to_string())?;
    }
    // Remove versões antigas (ignora as que estiverem em uso).
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with("spymesh_thumbs-") && n != name {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    let dll = dll_path.to_string_lossy().into_owned();
    let clsid_key = format!(r"Software\Classes\CLSID\{CLSID}");
    set_value(&clsid_key, None, "SpyMesh Thumbnail Provider")?;
    set_value(&format!(r"{clsid_key}\InprocServer32"), None, &dll)?;
    set_value(&format!(r"{clsid_key}\InprocServer32"), Some("ThreadingModel"), "Apartment")?;
    for ext in EXTENSIONS {
        set_value(&format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_SHELLEX}"), None, CLSID)?;
    }
    notify_shell();
    Ok(())
}

/// "Abrir no SpyMesh" no botão direito, apontando para o executável atual
/// (regravado a cada abertura, caso o app tenha mudado de pasta).
fn register_context_menu() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    for ext in EXTENSIONS {
        let key = context_menu_key(ext);
        set_value(&key, None, CONTEXT_MENU_LABEL)?;
        set_value(&key, Some("Icon"), &format!("\"{exe}\",0"))?;
        set_value(&format!(r"{key}\command"), None, &format!("\"{exe}\" \"%1\""))?;
    }
    Ok(())
}

/// `spymesh --unregister-thumbnails`: remove o registro (miniaturas e menu) e a DLL.
pub fn unregister() -> Result<(), String> {
    unsafe {
        for ext in EXTENSIONS {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(context_menu_key(ext)));
        }
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\Classes\CLSID\{CLSID}")));
        for ext in EXTENSIONS {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"Software\Classes\{ext}\ShellEx\{THUMBNAIL_SHELLEX}")));
        }
    }
    if let Some(base) = std::env::var_os("LOCALAPPDATA") {
        let _ = std::fs::remove_dir_all(std::path::Path::new(&base).join("SpyMesh"));
    }
    notify_shell();
    Ok(())
}

fn set_value(key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    let mut hkey = HKEY::default();
    unsafe {
        let err = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        );
        if err != ERROR_SUCCESS {
            return Err(format!("RegCreateKeyExW({key}): {err:?}"));
        }
        let data: Vec<u8> = value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let name = name.map(HSTRING::from);
        let err = RegSetValueExW(hkey, name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr())), None, REG_SZ, Some(&data));
        let _ = RegCloseKey(hkey);
        if err != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW({key}): {err:?}"));
        }
    }
    Ok(())
}

fn notify_shell() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

//! Textos da interface em todos os idiomas, e a escolha do idioma.
//!
//! O idioma segue o do sistema, a menos que a pessoa escolha outro na janela "Sobre"
//! (gravado num arquivo de configuração). `SPYMESH_LANG=fr` força um, para testes.
//!
//! Para acrescentar um idioma: uma variante em `Lang`, um item em `LANGS` e uma
//! coluna em cada texto (o compilador acusa as que faltarem).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    En,
    Pt,
    Es,
    Fr,
    Zh,
    It,
}

/// (idioma, código, nome no próprio idioma), na ordem das colunas de `texts!`.
pub const LANGS: [(Lang, &str, &str); 6] = [
    (Lang::En, "en", "English"),
    (Lang::Pt, "pt", "Português"),
    (Lang::Es, "es", "Español"),
    (Lang::Fr, "fr", "Français"),
    (Lang::Zh, "zh", "简体中文"),
    (Lang::It, "it", "Italiano"),
];

const UNSET: u8 = u8::MAX;
static CURRENT: AtomicU8 = AtomicU8::new(UNSET);

/// Idioma em uso. Na primeira chamada, descobre qual é.
pub fn current() -> Lang {
    let index = CURRENT.load(Ordering::Relaxed);
    if let Some(l) = LANGS.get(index as usize) {
        return l.0;
    }
    let lang = std::env::var("SPYMESH_LANG").ok().and_then(|c| parse(&c)).or_else(chosen).unwrap_or_else(system);
    CURRENT.store(lang as u8, Ordering::Relaxed);
    lang
}

/// Idioma escolhido pela pessoa; `None` = o do sistema.
pub fn chosen() -> Option<Lang> {
    parse(&std::fs::read_to_string(config_file()?).ok()?)
}

/// Troca o idioma e grava a escolha (`None` volta a seguir o sistema).
pub fn choose(lang: Option<Lang>) {
    CURRENT.store(lang.unwrap_or_else(system) as u8, Ordering::Relaxed);
    if let Err(e) = save(lang) {
        eprintln!("SpyMesh: could not save the language: {e}");
    }
}

fn save(lang: Option<Lang>) -> std::io::Result<()> {
    let Some(file) = config_file() else { return Ok(()) };
    match lang {
        Some(lang) => {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(file, LANGS[lang as usize].1)
        }
        None if file.exists() => std::fs::remove_file(file),
        None => Ok(()),
    }
}

fn config_file() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/SpyMesh")
    } else if cfg!(windows) {
        var("APPDATA")?.join("SpyMesh")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?.join("spymesh")
    };
    Some(dir.join("language"))
}

/// "pt-BR", "zh_CN.UTF-8", "fr" → idioma. O chinês é sempre o simplificado.
fn parse(code: &str) -> Option<Lang> {
    let base = code.trim().split(['-', '_', '.', '@']).next()?.to_lowercase();
    LANGS.iter().find(|l| l.1 == base).map(|l| l.0)
}

/// O primeiro idioma preferido do sistema que temos; senão, inglês.
fn system() -> Lang {
    system_codes().iter().find_map(|c| parse(c)).unwrap_or(Lang::En)
}

#[cfg(target_os = "macos")]
fn system_codes() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|s| s.to_string()).collect()
}

#[cfg(windows)]
fn system_codes() -> Vec<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    use windows::core::PWSTR;
    // Lista de nomes separados por zero, com um zero extra no fim.
    let (mut count, mut size) = (0u32, 0u32);
    unsafe {
        let _ = GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut size);
        let mut buf = vec![0u16; size as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(buf.as_mut_ptr())), &mut size).is_err() {
            return Vec::new();
        }
        buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_codes() -> Vec<String> {
    let var = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    // Mesma ordem do gettext: LANGUAGE é uma lista e vale mais, exceto na localidade "C".
    let Some(locale) = var("LC_ALL").or_else(|| var("LC_MESSAGES")).or_else(|| var("LANG")) else { return Vec::new() };
    if matches!(locale.split('.').next(), Some("C" | "POSIX")) {
        return Vec::new();
    }
    let mut codes: Vec<String> = var("LANGUAGE").map(|l| l.split(':').map(str::to_string).collect()).unwrap_or_default();
    codes.push(locale);
    codes
}

/// Declara uma função por texto. `{}` é trocado pelo argumento com `fill`.
macro_rules! texts {
    ($($name:ident: $en:literal, $pt:literal, $es:literal, $fr:literal, $zh:literal, $it:literal;)*) => {
        $(pub fn $name() -> &'static str {
            [$en, $pt, $es, $fr, $zh, $it][current() as usize]
        })*
        #[cfg(test)]
        const ALL: &[(&str, [&str; 6])] = &[$((stringify!($name), [$en, $pt, $es, $fr, $zh, $it])),*];
    };
}

/// Põe `value` no lugar de `{}`.
pub fn fill(text: &str, value: impl std::fmt::Display) -> String {
    text.replacen("{}", &value.to_string(), 1)
}

texts! {
    // Janela principal
    drop_here:
        "Drop an STL, 3MF or OBJ file here",
        "Arraste um arquivo STL, 3MF ou OBJ para cá",
        "Arrastra aquí un archivo STL, 3MF u OBJ",
        "Déposez ici un fichier STL, 3MF ou OBJ",
        "将 STL、3MF 或 OBJ 文件拖到此处",
        "Trascina qui un file STL, 3MF o OBJ";
    open_file: "Open file…", "Abrir arquivo…", "Abrir archivo…", "Ouvrir un fichier…", "打开文件…", "Apri file…";
    models_filter: "3D models", "Modelos 3D", "Modelos 3D", "Modèles 3D", "3D 模型", "Modelli 3D";
    opening: "Opening {}…", "Abrindo {}…", "Abriendo {}…", "Ouverture de {}…", "正在打开 {}…", "Apertura di {}…";
    hint:
        "Drag: rotate · Wheel or pinch: zoom · Shift+drag or right button: pan · Double-click: reset view",
        "Arraste: girar · Roda ou pinça: zoom · Shift+arraste ou botão direito: mover · Duplo clique: reenquadrar",
        "Arrastrar: girar · Rueda o pellizco: zoom · Mayús+arrastrar o botón derecho: mover · Doble clic: reencuadrar",
        "Glisser : pivoter · Molette ou pincement : zoom · Maj+glisser ou bouton droit : déplacer · Double-clic : recadrer",
        "拖动：旋转 · 滚轮或双指捏合：缩放 · Shift+拖动或右键：平移 · 双击：重置视图",
        "Trascina: ruota · Rotellina o pizzico: zoom · Maiusc+trascina o tasto destro: sposta · Doppio clic: reinquadra";
    // Pré-visualização do Quick Look
    preview_hint:
        "Drag: rotate · Wheel or pinch: zoom · Shift+drag: pan · ⟲: reset view",
        "Arraste: girar · Roda ou pinça: zoom · Shift+arraste: mover · ⟲: reenquadrar",
        "Arrastrar: girar · Rueda o pellizco: zoom · Mayús+arrastrar: mover · ⟲: reencuadrar",
        "Glisser : pivoter · Molette ou pincement : zoom · Maj+glisser : déplacer · ⟲ : recadrer",
        "拖动：旋转 · 滚轮或双指捏合：缩放 · Shift+拖动：平移 · ⟲：重置视图",
        "Trascina: ruota · Rotellina o pizzico: zoom · Maiusc+trascina: sposta · ⟲: reinquadra";
    reset_view: "Reset view", "Reenquadrar", "Reencuadrar", "Recadrer", "重置视图", "Reinquadra";
    // Sobre e atualizações
    about: "About", "Sobre", "Acerca de", "À propos", "关于", "Informazioni";
    about_app:
        "About SpyMesh", "Sobre o SpyMesh", "Acerca de SpyMesh", "À propos de SpyMesh", "关于 SpyMesh", "Informazioni su SpyMesh";
    version: "Version {}", "Versão {}", "Versión {}", "Version {}", "版本 {}", "Versione {}";
    tagline:
        "A simple 3D viewer for STL, 3MF and OBJ.",
        "Visualizador 3D simples para STL, 3MF e OBJ.",
        "Un visor 3D sencillo para STL, 3MF y OBJ.",
        "Une visionneuse 3D simple pour STL, 3MF et OBJ.",
        "简单的 STL、3MF 和 OBJ 三维查看器。",
        "Un semplice visualizzatore 3D per STL, 3MF e OBJ.";
    source_code: "Code on GitHub", "Código no GitHub", "Código en GitHub", "Code sur GitHub", "GitHub 上的源代码", "Codice su GitHub";
    language: "Language", "Idioma", "Idioma", "Langue", "语言", "Lingua";
    language_auto:
        "Automatic (system)", "Automático (sistema)", "Automático (sistema)", "Automatique (système)", "自动（跟随系统）", "Automatica (sistema)";
    check_updates:
        "Check for updates",
        "Verificar atualizações",
        "Buscar actualizaciones",
        "Rechercher des mises à jour",
        "检查更新",
        "Verifica aggiornamenti";
    checking: "Checking…", "Verificando…", "Buscando…", "Recherche…", "正在检查…", "Verifica in corso…";
    up_to_date:
        "You are using the latest version.",
        "Você está usando a versão mais recente.",
        "Estás usando la versión más reciente.",
        "Vous utilisez la version la plus récente.",
        "您使用的已是最新版本。",
        "Stai usando la versione più recente.";
    new_version:
        "New version available: {}",
        "Nova versão disponível: {}",
        "Nueva versión disponible: {}",
        "Nouvelle version disponible : {}",
        "有新版本：{}",
        "Nuova versione disponibile: {}";
    download: "Download", "Baixar", "Descargar", "Télécharger", "下载", "Scarica";
    not_now: "Not now", "Agora não", "Ahora no", "Pas maintenant", "以后再说", "Non ora";
    check_failed:
        "Could not check: {}",
        "Não foi possível verificar: {}",
        "No se pudo comprobar: {}",
        "Vérification impossible : {}",
        "无法检查：{}",
        "Impossibile verificare: {}";
    // Menu do app no macOS (nomes usados pelo próprio sistema)
    menu_services: "Services", "Serviços", "Servicios", "Services", "服务", "Servizi";
    menu_hide: "Hide SpyMesh", "Ocultar SpyMesh", "Ocultar SpyMesh", "Masquer SpyMesh", "隐藏 SpyMesh", "Nascondi SpyMesh";
    menu_hide_others: "Hide Others", "Ocultar Outros", "Ocultar otros", "Masquer les autres", "隐藏其他", "Nascondi altre";
    menu_show_all: "Show All", "Mostrar Tudo", "Mostrar todo", "Tout afficher", "全部显示", "Mostra tutte";
    menu_quit: "Quit SpyMesh", "Encerrar SpyMesh", "Salir de SpyMesh", "Quitter SpyMesh", "退出 SpyMesh", "Esci da SpyMesh";
    // Botão direito no Explorer (o instalador grava o mesmo texto: veja Cargo.toml)
    open_in_app:
        "Open in SpyMesh", "Abrir no SpyMesh", "Abrir en SpyMesh", "Ouvrir dans SpyMesh", "用 SpyMesh 打开", "Apri in SpyMesh";
    // Erros
    err_format:
        "unsupported format (use STL, 3MF or OBJ)",
        "formato não suportado (use STL, 3MF ou OBJ)",
        "formato no compatible (usa STL, 3MF u OBJ)",
        "format non pris en charge (utilisez STL, 3MF ou OBJ)",
        "不支持的格式（请使用 STL、3MF 或 OBJ）",
        "formato non supportato (usa STL, 3MF o OBJ)";
    err_invalid: "invalid file ({})", "arquivo inválido ({})", "archivo no válido ({})", "fichier invalide ({})", "文件无效（{}）", "file non valido ({})";
    err_empty:
        "the file has no triangles",
        "o arquivo não tem triângulos",
        "el archivo no tiene triángulos",
        "le fichier ne contient aucun triangle",
        "文件中没有三角形",
        "il file non contiene triangoli";
    err_offline:
        "no connection to GitHub ({})",
        "sem conexão com o GitHub ({})",
        "sin conexión con GitHub ({})",
        "pas de connexion à GitHub ({})",
        "无法连接 GitHub（{}）",
        "nessuna connessione a GitHub ({})";
    err_github:
        "GitHub answered {}", "o GitHub respondeu {}", "GitHub respondió {}", "GitHub a répondu {}", "GitHub 返回 {}", "GitHub ha risposto {}";
    err_opengl:
        "OpenGL is not available", "OpenGL indisponível", "OpenGL no está disponible", "OpenGL n’est pas disponible", "OpenGL 不可用", "OpenGL non è disponibile";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langs_match_columns() {
        for (i, l) in LANGS.iter().enumerate() {
            assert_eq!(l.0 as usize, i);
        }
    }

    #[test]
    fn every_text_is_translated() {
        for (name, texts) in ALL {
            let slots = texts[0].matches("{}").count();
            for (text, lang) in texts.iter().zip(LANGS) {
                assert!(!text.trim().is_empty(), "{name} {}", lang.1);
                assert_eq!(text.matches("{}").count(), slots, "{name} {}", lang.1);
            }
        }
    }

    #[test]
    fn parses_system_codes() {
        assert_eq!(parse("pt-BR"), Some(Lang::Pt));
        assert_eq!(parse("zh_CN.UTF-8"), Some(Lang::Zh));
        assert_eq!(parse("zh-Hans-CN"), Some(Lang::Zh));
        assert_eq!(parse("fr\n"), Some(Lang::Fr));
        assert_eq!(parse("es-419"), Some(Lang::Es));
        assert_eq!(parse("de-DE"), None);
        assert_eq!(parse(""), None);
    }

    #[test]
    fn fills_once() {
        assert_eq!(fill("a {} b", "{}"), "a {} b");
        assert_eq!(fill("v{}", 3), "v3");
    }
}

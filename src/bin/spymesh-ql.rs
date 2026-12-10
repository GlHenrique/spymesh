//! Extensão de miniaturas do Finder (Quick Look Thumbnail Extension).
//!
//! Este executável vai dentro de `SpyMesh.app/Contents/PlugIns/SpyMeshThumbnail.appex`.
//! O macOS o inicia sob demanda e chama `provideThumbnailForFileRequest:completionHandler:`
//! para cada arquivo .3mf que o Finder precisar mostrar.

#![cfg_attr(target_os = "macos", no_main)]

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("A extensão de miniaturas só existe no macOS.");
}

#[cfg(target_os = "macos")]
mod ql {
    use block2::DynBlock;
    use objc2::rc::Retained;
    use objc2::{define_class, ClassType};
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_quick_look_thumbnailing::{QLFileThumbnailRequest, QLThumbnailProvider, QLThumbnailReply};

    define_class!(
        #[unsafe(super(QLThumbnailProvider))]
        #[name = "SpyMeshThumbnailProvider"]
        pub struct Provider;

        impl Provider {
            #[unsafe(method(provideThumbnailForFileRequest:completionHandler:))]
            fn provide(
                &self,
                request: &QLFileThumbnailRequest,
                handler: &DynBlock<dyn Fn(*mut QLThumbnailReply, *mut objc2_foundation::NSError)>,
            ) {
                match make_reply(request) {
                    Some(reply) => handler.call((Retained::as_ptr(&reply) as *mut _, std::ptr::null_mut())),
                    // Sem resposta: o Finder mantém o ícone padrão.
                    None => handler.call((std::ptr::null_mut(), std::ptr::null_mut::<NSError>())),
                }
            }
        }
    );

    fn make_reply(request: &QLFileThumbnailRequest) -> Option<Retained<QLThumbnailReply>> {
        let (url, max, scale) = unsafe { (request.fileURL(), request.maximumSize(), request.scale()) };
        let path = url.path()?.to_string();
        let size = (max.width.max(max.height) * scale.max(1.0)).clamp(32.0, 1024.0) as u32;
        let png = spymesh::raster::thumbnail_png(path.as_ref(), size).ok()?;

        let out = std::env::temp_dir().join(format!(
            "spymesh-{}-{}.png",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos()
        ));
        std::fs::write(&out, png).ok()?;
        let out_url = NSURL::fileURLWithPath(&NSString::from_str(out.to_str()?));
        Some(unsafe { QLThumbnailReply::replyWithImageFileURL(&out_url) })
    }

    unsafe extern "C" {
        fn NSExtensionMain(argc: i32, argv: *const *const std::ffi::c_char) -> i32;
    }

    #[unsafe(no_mangle)]
    extern "C" fn main(argc: i32, argv: *const *const std::ffi::c_char) -> i32 {
        // Registra a classe antes que o sistema a procure pelo nome (NSExtensionPrincipalClass).
        let _ = Provider::class();
        unsafe { NSExtensionMain(argc, argv) }
    }
}

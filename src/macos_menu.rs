//! Menu do app no macOS: "Sobre o SpyMesh" abre a nossa janela (com a versão e a
//! verificação de atualizações) e "Verificar atualizações…" vem logo abaixo.
//!
//! O winit cria um menu padrão ao iniciar; aqui só ajustamos o primeiro submenu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSMenuItem};
use objc2_foundation::NSString;

use crate::open_requests::{push_ui, UiRequest};

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SpyMeshMenuHandler"]
    struct Handler;

    impl Handler {
        #[unsafe(method(showAbout:))]
        fn show_about(&self, _sender: Option<&AnyObject>) {
            push_ui(UiRequest::About);
        }

        #[unsafe(method(checkForUpdates:))]
        fn check_for_updates(&self, _sender: Option<&AnyObject>) {
            push_ui(UiRequest::CheckForUpdates);
        }
    }
);

pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let Some(main_menu) = app.mainMenu() else { return };
    let Some(app_menu) = main_menu.itemAtIndex(0).and_then(|item| item.submenu()) else { return };

    // O winit usa o nome do executável ("Hide spymesh", "Quit spymesh").
    for i in 0..app_menu.numberOfItems() {
        if let Some(item) = app_menu.itemAtIndex(i) {
            let title = item.title().to_string();
            if title.contains("spymesh") {
                item.setTitle(&NSString::from_str(&title.replace("spymesh", "SpyMesh")));
            }
        }
    }

    let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(), init] };
    let about_sel: Sel = sel!(orderFrontStandardAboutPanel:);
    let about_index = (0..app_menu.numberOfItems()).find(|&i| {
        app_menu.itemAtIndex(i).and_then(|item| item.action()) == Some(about_sel)
    });

    let insert_at = match about_index.and_then(|i| app_menu.itemAtIndex(i).map(|item| (i, item))) {
        Some((i, about)) => {
            about.setTitle(&NSString::from_str("Sobre o SpyMesh"));
            unsafe {
                about.setTarget(Some(&handler));
                about.setAction(Some(sel!(showAbout:)));
            }
            i + 1
        }
        None => 0,
    };

    let check = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Verificar atualizações…"),
            Some(sel!(checkForUpdates:)),
            &NSString::from_str(""),
        )
    };
    unsafe { check.setTarget(Some(&handler)) };
    app_menu.insertItem_atIndex(&check, insert_at);

    // O item guarda o alvo sem retê-lo: o handler vive até o fim do programa.
    std::mem::forget(handler);
}

//! Menu do app no macOS: "Sobre o SpyMesh" abre a nossa janela (com a versão e a
//! verificação de atualizações) e "Verificar atualizações…" vem logo abaixo.
//!
//! O winit cria um menu padrão ao iniciar; aqui só ajustamos o primeiro submenu.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{define_class, msg_send, sel, AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSMenuItem};
use objc2_foundation::NSString;

use crate::i18n;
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

    let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(), init] };
    let about_sel: Sel = sel!(orderFrontStandardAboutPanel:);
    let about_index = (0..app_menu.numberOfItems()).find(|&i| {
        app_menu.itemAtIndex(i).and_then(|item| item.action()) == Some(about_sel)
    });

    let insert_at = match about_index.and_then(|i| app_menu.itemAtIndex(i).map(|item| (i, item))) {
        Some((i, about)) => {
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
            &NSString::from_str(""),
            Some(sel!(checkForUpdates:)),
            &NSString::from_str(""),
        )
    };
    unsafe { check.setTarget(Some(&handler)) };
    app_menu.insertItem_atIndex(&check, insert_at);

    // O item guarda o alvo sem retê-lo: o handler vive até o fim do programa.
    std::mem::forget(handler);
    set_titles();
}

/// Escreve os títulos no idioma atual. O winit cria o menu em inglês e com o nome do
/// executável ("Quit spymesh"); os itens são reconhecidos pela ação.
pub fn set_titles() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(main_menu) = NSApplication::sharedApplication(mtm).mainMenu() else { return };
    let Some(app_menu) = main_menu.itemAtIndex(0).and_then(|item| item.submenu()) else { return };
    let titles = [
        (sel!(showAbout:), i18n::about_app().to_string()),
        (sel!(checkForUpdates:), format!("{}…", i18n::check_updates())),
        (sel!(hide:), i18n::menu_hide().to_string()),
        (sel!(hideOtherApplications:), i18n::menu_hide_others().to_string()),
        (sel!(unhideAllApplications:), i18n::menu_show_all().to_string()),
        (sel!(terminate:), i18n::menu_quit().to_string()),
    ];
    for item in (0..app_menu.numberOfItems()).filter_map(|i| app_menu.itemAtIndex(i)) {
        // O único submenu é o de Serviços.
        let title = if item.submenu().is_some() {
            Some(i18n::menu_services())
        } else {
            titles.iter().find(|(action, _)| item.action() == Some(*action)).map(|(_, title)| title.as_str())
        };
        if let Some(title) = title {
            item.setTitle(&NSString::from_str(title));
        }
    }
}

//! Recebe arquivos abertos pelo Finder (duplo clique / "Abrir com…").
//!
//! O macOS entrega esses arquivos via Apple Event `odoc`, não via argv. Registramos
//! um handler em `applicationWillFinishLaunching` (antes do evento chegar) e
//! repassamos os caminhos para a fila `open_requests`.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, AnyThread};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSString};

const K_CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const K_AE_OPEN_DOCUMENTS: u32 = u32::from_be_bytes(*b"odoc");
const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "SpyMeshOpenHandler"]
    struct Handler;

    impl Handler {
        #[unsafe(method(willFinishLaunching:))]
        fn will_finish_launching(&self, _note: &NSNotification) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            let _: () = unsafe {
                msg_send![
                    &*manager,
                    setEventHandler: self,
                    andSelector: sel!(handleOpen:withReply:),
                    forEventClass: K_CORE_EVENT_CLASS,
                    andEventID: K_AE_OPEN_DOCUMENTS
                ]
            };
        }

        #[unsafe(method(handleOpen:withReply:))]
        fn handle_open(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let list: Option<Retained<NSAppleEventDescriptor>> =
                unsafe { msg_send![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] };
            let Some(list) = list else { return };
            let count = list.numberOfItems();
            // Uma lista de 0 itens significa que o próprio descritor é o arquivo.
            let items: Vec<Retained<NSAppleEventDescriptor>> = if count == 0 {
                vec![list]
            } else {
                (1..=count).filter_map(|i| list.descriptorAtIndex(i)).collect()
            };
            for item in items {
                if let Some(path) = item.fileURLValue().and_then(|u| u.path()) {
                    crate::open_requests::push(path.to_string().into());
                }
            }
        }
    }
);

pub fn install() {
    let handler: Retained<Handler> = unsafe { msg_send![Handler::alloc(), init] };
    unsafe {
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            &handler,
            sel!(willFinishLaunching:),
            Some(&NSString::from_str("NSApplicationWillFinishLaunchingNotification")),
            None::<&AnyObject>,
        );
    }
    // Vive até o fim do programa.
    std::mem::forget(handler);
}

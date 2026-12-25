//! Pré-visualização 3D interativa no Quick Look (barra de espaço) e na galeria do Finder.
//!
//! Vai em `SpyMesh.app/Contents/PlugIns/SpyMeshPreview.appex`. Lê o modelo com o
//! mesmo código do app e o mostra numa SCNView (SceneKit), que já traz girar,
//! zoom e mover com mouse e trackpad, igual à pré-visualização de STL do macOS.

#![cfg_attr(target_os = "macos", no_main)]

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("A pré-visualização do Quick Look só existe no macOS.");
}

#[cfg(target_os = "macos")]
mod preview {
    use block2::DynBlock;
    use glam::Vec3;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObjectProtocol};
    use objc2::{define_class, ClassType, MainThreadMarker, MainThreadOnly};
    use spymesh::i18n;
    use std::cell::Cell;

    use objc2::{msg_send, sel, DefinedClass};
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSBezelStyle, NSButton, NSColor, NSImage, NSEvent, NSEventModifierFlags, NSFont, NSLineBreakMode, NSResponder,
        NSTextAlignment, NSTextField, NSView, NSViewController,
    };
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSArray, NSData, NSError, NSObject, NSString, NSURL};
    use objc2_quick_look_ui::QLPreviewingController;
    use objc2_scene_kit::{
        SCNAntialiasingMode, SCNCamera, SCNGeometry, SCNGeometryElement, SCNGeometryPrimitiveType, SCNGeometrySource,
        SCNGeometrySourceSemanticColor, SCNGeometrySourceSemanticNormal, SCNGeometrySourceSemanticVertex, SCNLightingModelBlinn, SCNNode, SCNScene,
        SCNMatrix4, SCNSceneRenderer, SCNVector3, SCNView,
    };

    #[derive(Default)]
    pub struct ViewState {
        home: Cell<Option<SCNMatrix4>>,
    }

    // SCNView com os mesmos controles do app: a roda do mouse dá zoom (no SceneKit
    // padrão só com Option), Shift+arraste (e botão direito, no Quick Look) movem.
    define_class!(
        #[unsafe(super(SCNView, NSView, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "SpyMeshSceneView"]
        #[ivars = ViewState]
        pub struct SceneView;

        impl SceneView {
            #[unsafe(method(scrollWheel:))]
            fn scroll_wheel(&self, event: &NSEvent) {
                if event.hasPreciseScrollingDeltas() {
                    // Trackpad: comportamento padrão do macOS (pinça = zoom).
                    let _: () = unsafe { msg_send![super(self), scrollWheel: event] };
                    return;
                }
                self.zoom(event.scrollingDeltaY());
            }

            #[unsafe(method(mouseDragged:))]
            fn mouse_dragged(&self, event: &NSEvent) {
                if event.modifierFlags().contains(NSEventModifierFlags::Shift) {
                    self.pan(event.deltaX(), event.deltaY());
                } else {
                    let _: () = unsafe { msg_send![super(self), mouseDragged: event] };
                }
            }

            #[unsafe(method(rightMouseDragged:))]
            fn right_mouse_dragged(&self, event: &NSEvent) {
                self.pan(event.deltaX(), event.deltaY());
            }

            #[unsafe(method(otherMouseDragged:))]
            fn other_mouse_dragged(&self, event: &NSEvent) {
                self.pan(event.deltaX(), event.deltaY());
            }

            /// Ação do botão ⟲.
            #[unsafe(method(resetCamera:))]
            fn reset_camera_action(&self, _sender: Option<&AnyObject>) {
                self.reset_camera();
            }
        }
    );

    impl SceneView {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let frame = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(800.0, 600.0));
            let this = mtm.alloc::<Self>().set_ivars(ViewState::default());
            unsafe { msg_send![super(this), initWithFrame: frame, options: std::ptr::null::<AnyObject>()] }
        }

        fn camera_distance(&self) -> f64 {
            unsafe {
                let Some(pov) = self.pointOfView() else { return 1.0 };
                let p = pov.position();
                let t = self.defaultCameraController().target();
                ((p.x - t.x).powi(2) + (p.y - t.y).powi(2) + (p.z - t.z).powi(2)).sqrt().max(1e-6)
            }
        }

        fn zoom(&self, delta: f64) {
            let distance = self.camera_distance();
            let step = distance * (1.0 - (-delta * 0.1).exp());
            unsafe { self.defaultCameraController().dollyToTarget(step as f32) };
        }

        fn pan(&self, dx: f64, dy: f64) {
            let height = self.bounds().size.height.max(1.0);
            let k = 2.0 * self.camera_distance() * (15f64.to_radians()).tan() / height;
            unsafe {
                self.defaultCameraController()
                    .translateInCameraSpaceByX_Y_Z((-dx * k) as f32, (dy * k) as f32, 0.0)
            };
        }

        fn remember_home(&self) {
            if let Some(pov) = unsafe { self.pointOfView() } {
                self.ivars().home.set(Some(unsafe { pov.transform() }));
            }
        }

        fn reset_camera(&self) {
            unsafe {
                let controller = self.defaultCameraController();
                controller.stopInertia();
                if let (Some(pov), Some(home)) = (self.pointOfView(), self.ivars().home.get()) {
                    pov.setTransform(home);
                }
                controller.setTarget(SCNVector3 { x: 0.0, y: 0.0, z: 0.0 });
            }
        }
    }

    define_class!(
        #[unsafe(super(NSViewController, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "SpyMeshPreviewController"]
        pub struct Controller;

        impl Controller {
            /// Sem nib: a vista é uma SCNView criada aqui.
            #[unsafe(method(loadView))]
            fn load_view(&self) {
                let mtm = MainThreadMarker::from(self);
                let view = SceneView::new(mtm);
                unsafe {
                    view.setAllowsCameraControl(true);
                    view.setAutoenablesDefaultLighting(true);
                    view.setBackgroundColor(&NSColor::clearColor());
                    view.setAntialiasingMode(SCNAntialiasingMode::Multisampling4X);
                }
                // Linha de instruções, discreta, no rodapé. Sem duplo clique nem botão direito: na
                // galeria do Finder o duplo clique abre o arquivo no app padrão e o botão direito
                // abre o menu do Finder. (No Quick Look o arraste com o botão direito ainda move,
                // só não é anunciado: a extensão não sabe onde está.)
                let hint = NSTextField::labelWithString(&NSString::from_str(i18n::preview_hint()), mtm);
                hint.setFont(Some(&NSFont::systemFontOfSize(11.0)));
                hint.setTextColor(Some(&NSColor::secondaryLabelColor()));
                hint.setAlignment(NSTextAlignment::Center);
                hint.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                hint.setFrame(CGRect::new(CGPoint::new(8.0, 8.0), CGSize::new(748.0, 16.0)));
                hint.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMaxYMargin);
                view.addSubview(&hint);

                // Botão ⟲ no canto inferior direito: volta à vista inicial.
                if let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str("arrow.counterclockwise"),
                    Some(&NSString::from_str(i18n::reset_view())),
                ) {
                    let button = unsafe {
                        NSButton::buttonWithImage_target_action(&image, Some(&view), Some(sel!(resetCamera:)), mtm)
                    };
                    button.setBezelStyle(NSBezelStyle::AccessoryBarAction);
                    button.setToolTip(Some(&NSString::from_str(i18n::reset_view())));
                    button.setFrame(CGRect::new(CGPoint::new(764.0, 4.0), CGSize::new(28.0, 22.0)));
                    button.setAutoresizingMask(
                        NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMaxYMargin,
                    );
                    view.addSubview(&button);
                }
                self.setView(&view);
            }
        }

        unsafe impl NSObjectProtocol for Controller {}

        unsafe impl QLPreviewingController for Controller {
            #[unsafe(method(preparePreviewOfFileAtURL:completionHandler:))]
            fn prepare_preview(&self, url: &NSURL, handler: &DynBlock<dyn Fn(*mut NSError)>) {
                let result = url
                    .path()
                    .ok_or_else(|| "URL sem caminho".to_string())
                    .and_then(|p| spymesh::mesh::load(p.to_string().as_ref()));
                match result {
                    Ok(mesh) => {
                        let view = self.view().downcast::<SceneView>().expect("loadView cria uma SceneView");
                        let scene = build_scene(&mesh);
                        unsafe { view.setScene(Some(&scene)) };
                        use_scene_camera(&view, &scene);
                        view.remember_home();
                        handler.call((std::ptr::null_mut(),));
                    }
                    Err(e) => {
                        let err = unsafe {
                            NSError::errorWithDomain_code_userInfo(&NSString::from_str("SpyMesh"), 1, None)
                        };
                        eprintln!("SpyMesh: {e}");
                        handler.call((Retained::as_ptr(&err) as *mut NSError,));
                    }
                }
            }
        }
    );

    /// Cor do vértice em espaço linear, como o SceneKit espera. Sem cor: cinza padrão.
    fn vertex_color(c: spymesh::mesh::Color) -> [f32; 3] {
        let srgb = if c[3] == 0 { [0.82; 3] } else { [c[0], c[1], c[2]].map(|v| v as f32 / 255.0) };
        srgb.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })
    }

    /// Monta a cena: modelo centralizado (Z-up → Y-up do SceneKit) e câmera em vista 3/4.
    fn build_scene(mesh: &spymesh::mesh::Mesh) -> Retained<SCNScene> {
        let (min, max) = mesh.bounds();
        let center = (Vec3::from(min) + Vec3::from(max)) / 2.0;
        let radius = ((Vec3::from(max) - Vec3::from(min)).length() / 2.0).max(1e-6);

        // Vértices intercalados: posição (3 floats), normal (3) e cor (3), já centralizados.
        let verts = spymesh::mesh::shade_vertices(mesh, 35.0);
        let mut data: Vec<f32> = Vec::with_capacity(verts.len() * 9);
        for v in &verts {
            data.extend((Vec3::from(v.position) - center).to_array());
            data.extend(v.normal);
            data.extend(vertex_color(v.color));
        }
        let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), data.len() * 4) };
        let vertex_data = NSData::with_bytes(bytes);
        let count = verts.len() as isize;
        let indices: Vec<u32> = (0..verts.len() as u32).collect();
        let index_bytes = unsafe { std::slice::from_raw_parts(indices.as_ptr().cast::<u8>(), indices.len() * 4) };
        let index_data = NSData::with_bytes(index_bytes);

        unsafe {
            let positions = SCNGeometrySource::geometrySourceWithData_semantic_vectorCount_floatComponents_componentsPerVector_bytesPerComponent_dataOffset_dataStride(
                &vertex_data, SCNGeometrySourceSemanticVertex, count, true, 3, 4, 0, 36,
            );
            let normals = SCNGeometrySource::geometrySourceWithData_semantic_vectorCount_floatComponents_componentsPerVector_bytesPerComponent_dataOffset_dataStride(
                &vertex_data, SCNGeometrySourceSemanticNormal, count, true, 3, 4, 12, 36,
            );
            let colors = SCNGeometrySource::geometrySourceWithData_semantic_vectorCount_floatComponents_componentsPerVector_bytesPerComponent_dataOffset_dataStride(
                &vertex_data, SCNGeometrySourceSemanticColor, count, true, 3, 4, 24, 36,
            );
            let element = SCNGeometryElement::geometryElementWithData_primitiveType_primitiveCount_bytesPerIndex(
                Some(&index_data),
                SCNGeometryPrimitiveType::Triangles,
                count / 3,
                4,
            );
            let geometry = SCNGeometry::geometryWithSources_elements(
                &NSArray::from_retained_slice(&[positions, normals, colors]),
                Some(&NSArray::from_retained_slice(&[element])),
            );
            if let Some(material) = geometry.firstMaterial() {
                material.setLightingModelName(SCNLightingModelBlinn);
                material.setDoubleSided(true);
                // A cor vem dos vértices (o SceneKit multiplica as duas).
                let white = NSColor::whiteColor();
                material.diffuse().setContents(Some(&*Retained::cast_unchecked::<AnyObject>(white)));
            }

            let scene = SCNScene::scene();
            let model = SCNNode::nodeWithGeometry(Some(&geometry));
            model.setEulerAngles(SCNVector3 { x: -std::f64::consts::FRAC_PI_2, y: 0.0, z: 0.0 });
            scene.rootNode().addChildNode(&model);

            // Mesmo ângulo do app: yaw -60°, pitch 25° (convertido para Y-up).
            let (yaw, pitch) = ((-60f64).to_radians(), 25f64.to_radians());
            let fov = 30f64;
            let distance = radius as f64 / (fov.to_radians() / 2.0).sin() * 1.1;
            let camera = SCNCamera::camera();
            camera.setFieldOfView(fov);
            camera.setAutomaticallyAdjustsZRange(true);
            let camera_node = SCNNode::node();
            camera_node.setCamera(Some(&camera));
            camera_node.setPosition(SCNVector3 {
                x: pitch.cos() * yaw.cos() * distance,
                y: pitch.sin() * distance,
                z: -pitch.cos() * yaw.sin() * distance,
            });
            camera_node.lookAt(SCNVector3 { x: 0.0, y: 0.0, z: 0.0 });
            scene.rootNode().addChildNode(&camera_node);
            scene
        }
    }

    /// A vista precisa usar a câmera que criamos (e não a padrão do SceneKit).
    pub fn use_scene_camera(view: &SCNView, scene: &SCNScene) {
        unsafe {
            let children = scene.rootNode().childNodes();
            if let Some(cam) = children.iter().find(|n| n.camera().is_some()) {
                view.setPointOfView(Some(&cam));
            }
        }
    }

    unsafe extern "C" {
        fn NSExtensionMain(argc: i32, argv: *const *const std::ffi::c_char) -> i32;
    }

    #[unsafe(no_mangle)]
    extern "C" fn main(argc: i32, argv: *const *const std::ffi::c_char) -> i32 {
        // Registra a classe antes que o sistema a procure pelo nome (NSExtensionPrincipalClass).
        let _ = Controller::class();
        unsafe { NSExtensionMain(argc, argv) }
    }
}

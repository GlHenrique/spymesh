//! Handler de miniaturas do Explorer do Windows (IThumbnailProvider).
//!
//! O Explorer carrega esta DLL (via COM) e entrega o conteúdo do arquivo como um
//! IStream. Lemos os bytes, desenhamos com o renderizador por software do SpyMesh
//! e devolvemos um HBITMAP 32 bits com transparência.
//!
//! O registro no sistema é feito pelo próprio SpyMesh.exe na primeira execução
//! (veja `src/windows_register.rs` no app).

/// CLSID do handler. Precisa ser o mesmo usado no registro (src/windows_register.rs).
pub const CLSID_STR: &str = "{71CF5FB2-C1E0-46DF-986A-C1171C6C043F}";

#[cfg(windows)]
mod com {
    use std::sync::Mutex;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_POINTER, S_FALSE, S_OK};
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDIBSection, DIB_RGB_COLORS, HBITMAP};
    use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl, IStream};
    use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
    use windows::Win32::UI::Shell::{IThumbnailProvider, IThumbnailProvider_Impl, WTS_ALPHATYPE, WTSAT_ARGB};
    use windows_core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, implement};

    const CLSID: GUID = GUID::from_u128(0x71cf5fb2_c1e0_46df_986a_c1171c6c043f);
    const MAX_BYTES: usize = 512 * 1024 * 1024;

    static LIVE_OBJECTS: AtomicUsize = AtomicUsize::new(0);

    #[implement(IInitializeWithStream, IThumbnailProvider)]
    struct Provider {
        data: Mutex<Option<Vec<u8>>>,
    }

    impl Provider {
        fn new() -> Self {
            LIVE_OBJECTS.fetch_add(1, Ordering::SeqCst);
            Self { data: Mutex::new(None) }
        }
    }

    impl Drop for Provider {
        fn drop(&mut self) {
            LIVE_OBJECTS.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl IInitializeWithStream_Impl for Provider_Impl {
        fn Initialize(&self, pstream: Ref<IStream>, _grfmode: u32) -> windows_core::Result<()> {
            let stream = pstream.ok()?;
            let mut bytes = Vec::new();
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let mut read = 0u32;
                let hr = unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)) };
                if hr.is_err() {
                    return Err(hr.into());
                }
                bytes.extend_from_slice(&buf[..read as usize]);
                if read == 0 || hr == S_FALSE || bytes.len() > MAX_BYTES {
                    break;
                }
            }
            *self.data.lock().unwrap() = Some(bytes);
            Ok(())
        }
    }

    impl IThumbnailProvider_Impl for Provider_Impl {
        fn GetThumbnail(&self, cx: u32, phbmp: *mut HBITMAP, pdwalpha: *mut WTS_ALPHATYPE) -> windows_core::Result<()> {
            if phbmp.is_null() || pdwalpha.is_null() {
                return Err(E_POINTER.into());
            }
            let data = self.data.lock().unwrap();
            let bytes = data.as_deref().ok_or(windows_core::Error::from(E_FAIL))?;
            let mesh = spymesh::mesh::load_bytes(bytes).map_err(|_| windows_core::Error::from(E_FAIL))?;
            let size = cx.clamp(16, 1024);
            let image = spymesh::raster::render(&mesh, size);
            let pixels = image.to_bgra_premultiplied();

            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: image.width as i32,
                    biHeight: -(image.height as i32), // de cima para baixo
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let hbmp = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
            if bits.is_null() {
                return Err(E_FAIL.into());
            }
            unsafe {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
                *phbmp = hbmp;
                *pdwalpha = WTSAT_ARGB;
            }
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct Factory;

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(&self, outer: Ref<IUnknown>, riid: *const GUID, ppv: *mut *mut c_void) -> windows_core::Result<()> {
            if ppv.is_null() {
                return Err(E_POINTER.into());
            }
            unsafe { *ppv = std::ptr::null_mut() };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let unknown: IUnknown = Provider::new().into();
            unsafe { unknown.query(riid, ppv).ok() }
        }

        fn LockServer(&self, _lock: BOOL) -> windows_core::Result<()> {
            Ok(())
        }
    }

    #[unsafe(no_mangle)]
    extern "system" fn DllGetClassObject(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> HRESULT {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return E_POINTER;
        }
        unsafe { *ppv = std::ptr::null_mut() };
        if unsafe { *rclsid } != CLSID {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        unsafe { factory.query(riid, ppv) }
    }

    #[unsafe(no_mangle)]
    extern "system" fn DllCanUnloadNow() -> HRESULT {
        if LIVE_OBJECTS.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE }
    }
}

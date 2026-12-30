//! Keep the graphics and shell DLLs off the JPEG startup path. Resolve only named
//! Windows components in System32. Each entry stays valid for the process lifetime.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows::{
    Win32::Graphics::{
        Direct2D::{
            D2D1_FACTORY_OPTIONS, D2D1_FACTORY_TYPE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
            ID2D1Factory,
        },
        DirectWrite::{DWRITE_FACTORY_TYPE, DWRITE_FACTORY_TYPE_SHARED, IDWriteFactory},
    },
    core::{GUID, HRESULT, Interface, Result, Type},
};
use windows_sys::{
    Win32::{
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::{Controls::Dialogs::OPENFILENAMEW, Shell::HDROP},
    },
    w,
};

// The signature at each call site matches the corresponding windows-rs binding.
// Cache missing exports too, so an unavailable component is not retried per frame.
macro_rules! resolve {
    ($library:literal, $symbol:literal, $signature:ty) => {{
        type Proc = $signature;
        static ENTRY: OnceLock<Option<Proc>> = OnceLock::new();
        *ENTRY.get_or_init(|| unsafe {
            let dll = LoadLibraryExW(w!($library), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if dll.is_null() {
                return None;
            }
            let proc = GetProcAddress(dll, concat!($symbol, "\0").as_ptr())?;
            Some(std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                Proc,
            >(proc))
        })
    }};
}

// Only a worker that decodes a WIC format needs the COM runtime. Keep the
// initialization and its matching teardown on that thread.
pub struct Apartment {
    uninitialize: unsafe extern "system" fn(),
    _thread: std::marker::PhantomData<*mut ()>,
}
impl Apartment {
    pub fn enter() -> Result<Self> {
        let init = resolve!(
            "ole32.dll",
            "CoInitializeEx",
            unsafe extern "system" fn(*const c_void, u32) -> HRESULT
        )
        .ok_or_else(windows::core::Error::from_thread)?;
        let uninitialize = resolve!("ole32.dll", "CoUninitialize", unsafe extern "system" fn())
            .ok_or_else(windows::core::Error::from_thread)?;
        unsafe {
            init(
                null(),
                windows::Win32::System::Com::COINIT_MULTITHREADED.0 as u32,
            )
            .ok()?
        };
        Ok(Self {
            uninitialize,
            _thread: std::marker::PhantomData,
        })
    }
    pub fn create<T: Interface>(&self, id: &GUID) -> Result<T> {
        let create = resolve!(
            "ole32.dll",
            "CoCreateInstance",
            unsafe extern "system" fn(
                *const GUID,
                *mut c_void,
                u32,
                *const GUID,
                *mut *mut c_void,
            ) -> HRESULT
        )
        .ok_or_else(windows::core::Error::from_thread)?;
        let mut out = null_mut();
        unsafe {
            create(
                id,
                null_mut(),
                windows::Win32::System::Com::CLSCTX_INPROC_SERVER.0,
                &T::IID,
                &mut out,
            )
            .ok()?;
            // A successful CoCreateInstance supplies one owned reference for T::IID.
            if out.is_null() {
                return Err(windows::core::Error::empty());
            }
            Ok(T::from_raw(out))
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { (self.uninitialize)() }
    }
}

pub fn drawing_factory() -> Result<ID2D1Factory> {
    let make = resolve!(
        "d2d1.dll",
        "D2D1CreateFactory",
        unsafe extern "system" fn(
            D2D1_FACTORY_TYPE,
            *const GUID,
            *const D2D1_FACTORY_OPTIONS,
            *mut *mut c_void,
        ) -> HRESULT
    )
    .ok_or_else(windows::core::Error::from_thread)?;
    let mut out = null_mut();
    unsafe {
        make(
            D2D1_FACTORY_TYPE_SINGLE_THREADED,
            &ID2D1Factory::IID,
            null(),
            &mut out,
        )
        .ok()?;
        Type::from_abi(out)
    }
}
pub fn text_factory() -> Result<IDWriteFactory> {
    let make = resolve!(
        "dwrite.dll",
        "DWriteCreateFactory",
        unsafe extern "system" fn(DWRITE_FACTORY_TYPE, *const GUID, *mut *mut c_void) -> HRESULT
    )
    .ok_or_else(windows::core::Error::from_thread)?;
    let mut out = null_mut();
    unsafe {
        make(DWRITE_FACTORY_TYPE_SHARED, &IDWriteFactory::IID, &mut out).ok()?;
        Type::from_abi(out)
    }
}

pub unsafe fn open_file(dialog: *mut OPENFILENAMEW) -> bool {
    let open = resolve!(
        "comdlg32.dll",
        "GetOpenFileNameW",
        unsafe extern "system" fn(*mut OPENFILENAMEW) -> i32
    );
    open.is_some_and(|call| unsafe { call(dialog) != 0 })
}

pub unsafe fn query_drop(drop: HDROP, i: u32, buffer: *mut u16, length: u32) -> u32 {
    let query = resolve!(
        "shell32.dll",
        "DragQueryFileW",
        unsafe extern "system" fn(HDROP, u32, *mut u16, u32) -> u32
    );
    query.map_or(0, |call| unsafe { call(drop, i, buffer, length) })
}

pub unsafe fn finish_drop(drop: HDROP) {
    let finish = resolve!(
        "shell32.dll",
        "DragFinish",
        unsafe extern "system" fn(HDROP)
    );
    if let Some(call) = finish {
        unsafe { call(drop) }
    }
}

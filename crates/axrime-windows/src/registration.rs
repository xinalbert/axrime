use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr;

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, ERROR_FILE_NOT_FOUND, HMODULE,
    RPC_E_CHANGED_MODE, S_FALSE,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::TextServices::*;
use windows_core::{BOOL, GUID, HRESULT, IUnknown, Interface, PCWSTR, Ref, Result, implement, w};

pub(crate) const SERVICE: GUID = GUID::from_u128(0x3ec77242_1da9_4819_80c5_24b587459dd3);
const PROFILE: GUID = GUID::from_u128(0x72418f8d_bbf7_426f_a510_0a1280488ef9);
const LANGUAGE: u16 = 0x0804;

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { out.write(ptr::null_mut()) };
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        unsafe { crate::service::text_service().query(iid, out).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() || iid.is_null() || class.is_null() {
        return E_POINTER;
    }
    unsafe { out.write(ptr::null_mut()) };
    if unsafe { *class } != SERVICE {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    unsafe { factory.query(iid, out) }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    // The registered window class and finishing candidate or settings work can
    // still use this module after the apartment has released its text service.
    S_FALSE
}

#[unsafe(no_mangle)]
extern "system" fn DllRegisterServer() -> HRESULT {
    com(|| registration(true)).into()
}

#[unsafe(no_mangle)]
extern "system" fn DllUnregisterServer() -> HRESULT {
    com(|| registration(false)).into()
}

pub(crate) fn module() -> Result<HMODULE> {
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllGetClassObject as *const u16),
            &mut module,
        )?;
    }
    Ok(module)
}

fn com(operation: impl FnOnce() -> Result<()>) -> Result<()> {
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if initialized != RPC_E_CHANGED_MODE {
            initialized.ok()?;
        }
        let result = operation();
        if initialized.is_ok() {
            CoUninitialize();
        }
        result
    }
}

fn registration(install: bool) -> Result<()> {
    const TIP_CATEGORIES: [GUID; 2] = [GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT];
    unsafe {
        let profiles: ITfInputProcessorProfiles =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        let categories: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        if install {
            write_registry()?;
            let register = || {
                let description: Vec<_> = "AxRime Pinyin".encode_utf16().collect();
                let icon = icon_path()
                    .ok()
                    .filter(|path| path.is_file())
                    .map(|path| path.as_os_str().encode_wide().collect::<Vec<_>>())
                    .unwrap_or_default();
                profiles.Register(&SERVICE)?;
                profiles.AddLanguageProfile(
                    &SERVICE,
                    LANGUAGE,
                    &PROFILE,
                    &description,
                    &icon,
                    0,
                )?;
                for category in &TIP_CATEGORIES {
                    categories.RegisterCategory(&SERVICE, category, &SERVICE)?;
                }
                Ok(())
            };
            if let Err(error) = register() {
                for category in &TIP_CATEGORIES {
                    let _ = categories.UnregisterCategory(&SERVICE, category, &SERVICE);
                }
                let _ = profiles.Unregister(&SERVICE);
                let _ = delete_registry();
                return Err(error);
            }
        } else {
            for category in &TIP_CATEGORIES {
                let _ = categories.UnregisterCategory(&SERVICE, category, &SERVICE);
            }
            let _ = profiles.RemoveLanguageProfile(&SERVICE, LANGUAGE, &PROFILE);
            let _ = profiles.Unregister(&SERVICE);
            delete_registry()?;
        }
    }
    Ok(())
}

fn registry_path() -> Vec<u16> {
    let guid = format!("{SERVICE:?}");
    format!("Software\\Classes\\CLSID\\{{{guid}}}\0")
        .encode_utf16()
        .collect()
}

fn delete_registry() -> Result<()> {
    let path = registry_path();
    let result = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, PCWSTR(path.as_ptr())) };
    if result == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        result.ok()
    }
}

fn module_file_name() -> Result<Vec<u16>> {
    let module = module()?;
    let mut file = vec![0_u16; 32768];
    let len = unsafe { GetModuleFileNameW(Some(module), &mut file) } as usize;
    if len == 0 || len == file.len() {
        return Err(windows_core::Error::from_win32());
    }
    file.truncate(len);
    Ok(file)
}

pub(crate) fn module_path() -> Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;

    Ok(std::ffi::OsString::from_wide(&module_file_name()?).into())
}

pub(crate) fn icon_path() -> Result<PathBuf> {
    Ok(module_path()?.with_file_name("axrime.ico"))
}

fn write_registry() -> Result<()> {
    let mut file = module_file_name()?;
    file.push(0);
    let mut path = registry_path();
    path.pop();
    path.extend("\\InprocServer32\0".encode_utf16());
    let mut key = HKEY::default();
    let model: Vec<_> = "Apartment\0".encode_utf16().collect();
    unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(path.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let set = |name, value: &[u16]| {
            let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), size_of_val(value));
            RegSetValueExW(key, name, None, REG_SZ, Some(bytes)).ok()
        };
        let result = set(PCWSTR::null(), &file).and_then(|()| set(w!("ThreadingModel"), &model));
        let _ = RegCloseKey(key);
        if result.is_err() {
            let _ = delete_registry();
        }
        result
    }
}

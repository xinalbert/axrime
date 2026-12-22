use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr;

use windows::Win32::Foundation::{E_FAIL, E_POINTER, POINT, RECT};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::{
    CopyIcon, GetSystemMetrics, HICON, IDI_APPLICATION, IMAGE_ICON, LR_LOADFROMFILE, LoadIconW,
    LoadImageW, SM_CXSMICON, SM_CYSMICON,
};
use windows_core::{BOOL, BSTR, Error, Interface, PCWSTR, Ref, Result, implement};

use crate::registration::{SERVICE, icon_path, module_path};

pub(crate) fn launch() -> Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let helper = module_path()?.with_file_name("axrime-settings.exe");
    Command::new(&helper)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|error| Error::new(E_FAIL, format!("{}: {error}", helper.display())))
}

pub(crate) fn label() -> &'static str {
    const CHINESE: u16 = 0x04;
    const PRIMARY_LANGUAGE_MASK: u16 = 0x03ff;
    if unsafe { GetUserDefaultUILanguage() } & PRIMARY_LANGUAGE_MASK == CHINESE {
        "AxRime 设置…"
    } else {
        "AxRime Settings…"
    }
}

pub(crate) struct LanguageBar {
    manager: ITfLangBarItemMgr,
    item: ITfLangBarItem,
}

impl LanguageBar {
    pub(crate) fn register(thread: &ITfThreadMgr) -> Result<Self> {
        let manager = thread.cast::<ITfLangBarItemMgr>()?;
        let button: ITfLangBarItemButton = SettingsMenu.into();
        let item: ITfLangBarItem = button.into();
        unsafe { manager.AddItem(&item)? };
        Ok(Self { manager, item })
    }
}

impl Drop for LanguageBar {
    fn drop(&mut self) {
        let _ = unsafe { self.manager.RemoveItem(&self.item) };
    }
}

#[implement(ITfLangBarItemButton)]
struct SettingsMenu;

impl ITfLangBarItem_Impl for SettingsMenu_Impl {
    fn GetInfo(&self, info: *mut TF_LANGBARITEMINFO) -> Result<()> {
        let info = unsafe { info.as_mut() }.ok_or_else(|| Error::from_hresult(E_POINTER))?;
        *info = TF_LANGBARITEMINFO {
            clsidService: SERVICE,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: TF_LBI_STYLE_BTN_MENU | TF_LBI_STYLE_SHOWNINTRAY,
            ..Default::default()
        };
        for (target, code_unit) in info.szDescription.iter_mut().zip(label().encode_utf16()) {
            *target = code_unit;
        }
        Ok(())
    }

    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }

    fn Show(&self, _: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetTooltipString(&self) -> Result<BSTR> {
        Ok(label().into())
    }
}

const OPEN_SETTINGS: u32 = 1;

impl ITfLangBarItemButton_Impl for SettingsMenu_Impl {
    fn OnClick(&self, _: TfLBIClick, _: &POINT, _: *const RECT) -> Result<()> {
        Ok(())
    }

    fn InitMenu(&self, menu: Ref<'_, ITfMenu>) -> Result<()> {
        let name: Vec<_> = label().encode_utf16().collect();
        unsafe {
            menu.ok()?.AddMenuItem(
                OPEN_SETTINGS,
                0,
                Default::default(),
                Default::default(),
                &name,
                ptr::null_mut(),
            )
        }
    }

    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        if id == OPEN_SETTINGS {
            launch()?;
        }
        Ok(())
    }

    fn GetIcon(&self) -> Result<HICON> {
        icon_path()
            .and_then(|path| {
                let name: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
                // The filename stays live for the call. Without LR_SHARED the caller owns the icon.
                unsafe {
                    LoadImageW(
                        None,
                        PCWSTR(name.as_ptr()),
                        IMAGE_ICON,
                        GetSystemMetrics(SM_CXSMICON),
                        GetSystemMetrics(SM_CYSMICON),
                        LR_LOADFROMFILE,
                    )
                }
                .map(|handle| HICON(handle.0))
            })
            .or_else(|_| unsafe { CopyIcon(LoadIconW(None, IDI_APPLICATION)?) })
    }

    fn GetText(&self) -> Result<BSTR> {
        Ok(label().into())
    }
}

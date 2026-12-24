//! The apps folder of the shell, which lists the Start menu's apps as `Get-StartApps` does (`uwp-apps.ps1`, with no
//! PowerShell to start).

use serde_json::{Value, json};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoTaskMemFree};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};

use crate::windows_com::Com;

/// Every entry of the apps folder, as `{"name", "appId"}`.
pub(crate) fn start_apps() -> windows::core::Result<Value> {
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    // SAFETY: COM is initialized on this thread; `Next` writes at most the one slot that it is given.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut apps = Vec::new();
        loop {
            let mut one = [None];
            let mut count = 0;
            items.Next(&mut one, Some(&mut count))?;
            let Some(item) = one[0].take().filter(|_| count == 1) else {
                return Ok(Value::Array(apps));
            };
            let name = text(&item, SIGDN_NORMALDISPLAY);
            let id = text(&item, SIGDN_PARENTRELATIVEPARSING);
            if let (Some(name), Some(id)) = (name, id) {
                apps.push(json!({ "name": name, "appId": id }));
            }
        }
    }
}

fn text(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: the string that the call makes ends with a zero, is read, and is freed once.
    unsafe {
        let text = item.GetDisplayName(kind).ok()?;
        let read = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        read
    }
}

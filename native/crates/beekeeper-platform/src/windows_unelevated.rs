//! Opening programs, files and addresses without Beekeeper's own rights while it runs as administrator: the desktop's
//! Explorer, which runs as the user, is asked to (`IShellDispatch2::ShellExecute`), with arguments and a folder.

use beekeeper_core::actions::{ErrorKind, SystemError};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, IDispatch, IServiceProvider,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellView, IShellWindows,
    SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::core::{BSTR, Interface};

use crate::process::after_looking;
use crate::windows_com::Com;

/// `SW_SHOWNORMAL`.
const SHOWN: i32 = 1;

/// Has the desktop's Explorer open `target` with `arguments` in `directory` (its own when empty): nothing for a stop or
/// read-only mode that came while the desktop was looked for.
pub(crate) fn execute(target: &str, arguments: &str, directory: &str) -> Result<(), SystemError> {
    let _com = Com::new(COINIT_APARTMENTTHREADED);
    let refused = |error: windows::core::Error| {
        SystemError::new(
            ErrorKind::Failed,
            format!("Windows refused: {}", error.message()),
        )
    };
    after_looking(
        || desktop_shell().map_err(refused),
        |shell| {
            // SAFETY: COM is initialized on this thread, and every value that is passed lives through the call.
            unsafe {
                shell.ShellExecute(
                    &BSTR::from(target),
                    &VARIANT::from(arguments),
                    &VARIANT::from(directory),
                    &VARIANT::from("open"),
                    &VARIANT::from(SHOWN),
                )
            }
            .map_err(refused)
        },
    )
}

/// The `Shell.Application` of the desktop's own Explorer.
fn desktop_shell() -> windows::core::Result<IShellDispatch2> {
    // SAFETY: COM is initialized on this thread, and every value that is passed lives through its call.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let empty = VARIANT::default();
        let mut window = 0;
        let desktop: IDispatch =
            windows.FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut window, SWFO_NEEDDISPATCH)?;
        let services: IServiceProvider = desktop.cast()?;
        let browser: IShellBrowser = services.QueryService(&SID_STopLevelBrowser)?;
        let view: IShellView = browser.QueryActiveShellView()?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let folder: IShellFolderViewDual = background.cast()?;
        folder.Application()?.cast()
    }
}

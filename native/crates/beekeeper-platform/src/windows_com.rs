//! COM on the thread of a request, for as long as the value lives.

use windows::Win32::System::Com::{COINIT, CoInitializeEx, CoUninitialize};

pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn new(model: COINIT) -> Self {
        // SAFETY: no reserved pointer. A thread that has COM in another model already may use it, and is not ours to end.
        Self(unsafe { CoInitializeEx(None, model) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: ends what `new` began on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

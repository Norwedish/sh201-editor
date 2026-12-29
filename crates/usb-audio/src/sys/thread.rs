//! The priority of the sound's thread, and Ctrl+C for programs on a console.

use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::Threading::{
    AVRT_PRIORITY_CRITICAL, AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
    AvSetMmThreadPriority,
};
use windows_sys::core::{BOOL, w};

use super::succeeded;
use crate::error::AudioError;

/// Gives the current thread Windows' "Pro Audio" priority until it is
/// dropped. It belongs to that thread, so it cannot be sent to another.
pub struct ProAudio {
    task: HANDLE,
    _this_thread: PhantomData<*const ()>,
}

impl ProAudio {
    pub fn start() -> Result<Self, AudioError> {
        let mut index = 0;
        // SAFETY: the name is a NUL-terminated UTF-16 constant, and `index`
        // is a u32 to write to; both outlive the call.
        let task = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index) };
        succeeded(BOOL::from(!task.is_null()), "AvSetMmThreadCharacteristicsW")?;
        let pro_audio = Self {
            task,
            _this_thread: PhantomData,
        };
        // SAFETY: `task` is the handle the call above returned for this thread.
        let raised = unsafe { AvSetMmThreadPriority(task, AVRT_PRIORITY_CRITICAL) };
        succeeded(raised, "AvSetMmThreadPriority")?;
        Ok(pro_audio)
    }
}

impl Drop for ProAudio {
    fn drop(&mut self) {
        // SAFETY: `task` belongs to this thread, as the type is not Send, and
        // it is reverted only here. A failure leaves only the priority.
        unsafe { AvRevertMmThreadCharacteristics(self.task) };
    }
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "system" fn on_console_event(_event: u32) -> BOOL {
    STOP.store(true, Ordering::Relaxed);
    1
}

/// From now on, Ctrl+C no longer ends the program but makes
/// [`stop_requested`] true, so the program can stop its streams first.
pub fn stop_on_ctrl_c() -> Result<(), AudioError> {
    // SAFETY: the handler is a function that lives as long as the program,
    // and it only sets an atomic, which is allowed on any thread.
    let set = unsafe { SetConsoleCtrlHandler(Some(on_console_event), 1) };
    succeeded(set, "SetConsoleCtrlHandler")
}

pub fn stop_requested() -> bool {
    STOP.load(Ordering::Relaxed)
}

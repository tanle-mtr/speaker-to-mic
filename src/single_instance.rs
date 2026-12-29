use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, FALSE};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, ReleaseMutex, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};

const MUTEX_NAME: &str = "Local\\SpeakerToMic_SingleInstance_v3";

unsafe extern "system" {
    fn CreateMutexW(
        lp_mutex_attributes: *const std::ffi::c_void,
        b_initial_owner: i32,
        lp_name: *const u16,
    ) -> HANDLE;
    fn CreateEventW(
        lp_event_attributes: *const std::ffi::c_void,
        b_manual_reset: i32,
        b_initial_state: i32,
        lp_name: *const u16,
    ) -> HANDLE;
    fn SetEvent(h_event: HANDLE) -> i32;
    fn WaitForSingleObject(h_handle: HANDLE, dw_milliseconds: u32) -> u32;
    fn timeBeginPeriod(u_period: u32) -> u32;
}

const SHOW_EVENT_NAME: &str = "Local\\SpeakerToMic_ShowWindow_v3";
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 258;

/// Windows named mutex; dropping the guard releases the mutex and closes the handle.
pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Returns `None` only when another live instance actually owns the mutex.
    /// A non-blocking wait is authoritative: `CreateMutexW` does not reset the thread's
    /// last-error code on success, so checking `GetLastError()` alone can mistake a
    /// leftover `ERROR_ALREADY_EXISTS` (e.g. from opening the existing log file) for a
    /// running instance and make the very first window never appear.
    pub fn acquire() -> Option<Self> {
        let name: Vec<u16> = MUTEX_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), FALSE, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        // WAIT_OBJECT_0: acquired ownership; WAIT_ABANDONED: previous instance crashed,
        // ownership transferred to us; WAIT_TIMEOUT: a live instance holds it.
        if unsafe { WaitForSingleObject(handle, 0) } == WAIT_TIMEOUT {
            unsafe { CloseHandle(handle) };
            return None;
        }
        Some(Self { handle })
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.handle);
            CloseHandle(self.handle);
        }
    }
}

/// Signals the running GUI instance to show its window when a second launch is attempted.
pub struct ShowWindowSignal {
    handle: HANDLE,
}

impl ShowWindowSignal {
    pub fn open() -> Self {
        let name: Vec<u16> = SHOW_EVENT_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateEventW(std::ptr::null(), FALSE, FALSE, name.as_ptr()) };
        Self { handle }
    }

    pub fn notify(&self) {
        unsafe { SetEvent(self.handle) };
    }

    /// Non-blocking check; resets the auto-reset event when signalled.
    pub fn poll(&self) -> bool {
        unsafe { WaitForSingleObject(self.handle, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for ShowWindowSignal {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

/// Raise timer resolution to 1 ms and pin the calling thread to time-critical priority,
/// reducing scheduling jitter in the live capture thread.
pub fn boost_audio_timing() {
    unsafe {
        timeBeginPeriod(1);
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
}

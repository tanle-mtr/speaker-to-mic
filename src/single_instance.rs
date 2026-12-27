use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, FALSE};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, ReleaseMutex, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};

const MUTEX_NAME: &str = "Local\\SpeakerToMic_SingleInstance_v2";
const ERROR_ALREADY_EXISTS: u32 = 183;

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

const SHOW_EVENT_NAME: &str = "Local\\SpeakerToMic_ShowWindow_v2";
const WAIT_OBJECT_0: u32 = 0;

/// Windows named mutex; dropping the guard releases the mutex and closes the handle.
pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Returns `None` when another instance is already running.
    pub fn acquire() -> Option<Self> {
        let name: Vec<u16> = MUTEX_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), FALSE, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_ALREADY_EXISTS {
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

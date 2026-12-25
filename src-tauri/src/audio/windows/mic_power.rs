//! Invalidate microphone consent on suspend/resume, even while the main window is hidden.
use crate::audio::capture::CaptureErrorInfo;
use crate::error::AppError;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    PowerRegisterSuspendResumeNotification, PowerUnregisterSuspendResumeNotification,
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, HPOWERNOTIFY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMECRITICAL, PBT_APMRESUMESUSPEND,
    PBT_APMSUSPEND,
};

static EPOCH: AtomicU32 = AtomicU32::new(0);
pub fn epoch() -> u32 {
    EPOCH.load(Ordering::Acquire)
}

fn notify(counter: &AtomicU32, event: u32) {
    if matches!(
        event,
        PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMECRITICAL | PBT_APMRESUMESUSPEND
    ) {
        counter.fetch_add(1, Ordering::Release);
    }
}

// No window or stream pointers cross the callback boundary. Never block Windows.
unsafe extern "system" fn on_power(_: *const c_void, event: u32, _: *const c_void) -> u32 {
    notify(&EPOCH, event);
    0
}

pub struct Watch(HPOWERNOTIFY);

impl Watch {
    pub fn register() -> Result<Self, AppError> {
        let mut params = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power),
            Context: std::ptr::null_mut(),
        };
        let mut handle = std::ptr::null_mut();
        // Windows copies the callback and context during registration.
        let result = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                HANDLE(std::ptr::from_mut(&mut params).cast()),
                &mut handle,
            )
        };
        if result.0 != 0 {
            return Err(AppError::new(
                "mic_power_unavailable",
                format!("Cannot monitor Windows power changes ({}).", result.0),
            ));
        }
        Ok(Self(HPOWERNOTIFY(handle as isize)))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = PowerUnregisterSuspendResumeNotification(self.0);
        }
    }
}

pub fn check(confirmed: u32) -> Result<(), CaptureErrorInfo> {
    compare(confirmed, epoch())
}

fn compare(confirmed: u32, current: u32) -> Result<(), CaptureErrorInfo> {
    if confirmed == current {
        return Ok(());
    }
    Err(CaptureErrorInfo::new(
        "mic_power_changed",
        "Windows power state changed. Confirm the microphone again.",
        None,
        false,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sleep_and_resume_require_fresh_consent() {
        let counter = AtomicU32::new(0);
        notify(&counter, 0xffff);
        assert_eq!(counter.load(Ordering::Relaxed), 0);
        for event in [
            PBT_APMSUSPEND,
            PBT_APMRESUMEAUTOMATIC,
            PBT_APMRESUMECRITICAL,
            PBT_APMRESUMESUSPEND,
        ] {
            let old = counter.load(Ordering::Relaxed);
            notify(&counter, event);
            let new = counter.load(Ordering::Relaxed);
            let err = compare(old, new).unwrap_err();
            assert_eq!(err.code, "mic_power_changed");
            assert!(!err.recoverable);
            assert!(compare(new, new).is_ok());
        }
    }

    #[test]
    #[ignore = "Windows power notification service required; does not suspend the computer"]
    fn register_and_release_power_watch() {
        for _ in 0..50 {
            drop(Watch::register().unwrap());
        }
    }
}

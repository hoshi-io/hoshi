use objc2_foundation::NSString;
use tauri::AppHandle;

const LEVEL_ON: u32 = 255; // kIOPMAssertionLevelOn

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    // CFStringRef and NSString are interchangeable (toll-free bridged).
    fn IOPMAssertionCreateWithName(kind: &NSString, level: u32, name: &NSString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

/// Holds the power assertion id. macOS drops it if the app dies.
pub struct Blocker(Option<u32>);

impl Blocker {
    pub fn new(_app: AppHandle) -> Self {
        Self(None)
    }

    pub async fn set(&mut self, on: bool) -> Result<(), String> {
        if let Some(id) = self.0.take() {
            check(unsafe { IOPMAssertionRelease(id) })?;
        }
        if on {
            let kind = NSString::from_str("PreventUserIdleDisplaySleep");
            let name = NSString::from_str("Hoshi is playing video");
            let mut id = 0;
            check(unsafe { IOPMAssertionCreateWithName(&kind, LEVEL_ON, &name, &mut id) })?;
            self.0 = Some(id);
        }
        Ok(())
    }
}

fn check(code: i32) -> Result<(), String> {
    if code == 0 { Ok(()) } else { Err(format!("IOKit error {code:#x}")) }
}

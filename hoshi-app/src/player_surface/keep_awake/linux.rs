use std::collections::HashMap;

use gtk::gio::{self, prelude::*};
use gtk::glib::{self, Variant};
use tauri::AppHandle;

const REASON: &str = "Playing video";
const PORTAL_IDLE: u32 = 8;
const TIMEOUT_MS: i32 = 5000;

enum Handle {
    ScreenSaver(u32),
    Portal(String),
}

/// Lasts only as long as the connection that asked for it, so keep that open.
struct Lock {
    bus: gio::DBusConnection,
    handle: Handle,
}

pub struct Blocker(Option<Lock>);

impl Blocker {
    pub fn new(_app: AppHandle) -> Self {
        Self(None)
    }

    pub async fn set(&mut self, on: bool) -> Result<(), String> {
        let held = self.0.take();
        self.0 = tauri::async_runtime::spawn_blocking(move || {
            if let Some(lock) = held { release(lock)?; }
            if on { acquire().map(Some) } else { Ok(None) }
        })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e: glib::Error| e.to_string())?;
        Ok(())
    }
}

fn call(
    bus: &gio::DBusConnection, dest: &str, path: &str, iface: &str, method: &str, args: Option<&Variant>,
) -> Result<Variant, glib::Error> {
    bus.call_sync(
        Some(dest), path, iface, method, args, None,
        gio::DBusCallFlags::NONE, TIMEOUT_MS, gio::Cancellable::NONE,
    )
}

fn unexpected() -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::InvalidData, "unexpected reply to Inhibit")
}

fn acquire() -> Result<Lock, glib::Error> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let handle = screensaver_inhibit(&bus).or_else(|e| {
        tracing::debug!(error = %e, "no ScreenSaver service, trying the desktop portal");
        portal_inhibit(&bus)
    })?;
    Ok(Lock { bus, handle })
}

fn screensaver_inhibit(bus: &gio::DBusConnection) -> Result<Handle, glib::Error> {
    let name = "org.freedesktop.ScreenSaver";
    let reply = call(bus, name, "/org/freedesktop/ScreenSaver", name, "Inhibit", Some(&("Hoshi", REASON).to_variant()))?;
    let (cookie,) = reply.get::<(u32,)>().ok_or_else(unexpected)?;
    Ok(Handle::ScreenSaver(cookie))
}

fn portal_inhibit(bus: &gio::DBusConnection) -> Result<Handle, glib::Error> {
    let options = HashMap::from([("reason".to_string(), REASON.to_variant())]);
    let reply = call(
        bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Inhibit",
        "Inhibit",
        Some(&("", PORTAL_IDLE, options).to_variant()),
    )?;
    let handle = reply.try_child_value(0).and_then(|v| v.str().map(str::to_owned)).ok_or_else(unexpected)?;
    Ok(Handle::Portal(handle))
}

fn release(lock: Lock) -> Result<(), glib::Error> {
    let bus = &lock.bus;
    match lock.handle {
        Handle::ScreenSaver(cookie) => {
            let name = "org.freedesktop.ScreenSaver";
            call(bus, name, "/org/freedesktop/ScreenSaver", name, "UnInhibit", Some(&(cookie,).to_variant()))
        }
        Handle::Portal(handle) => {
            call(bus, "org.freedesktop.portal.Desktop", &handle, "org.freedesktop.portal.Request", "Close", None)
        }
    }
    .map(|_| ())
}

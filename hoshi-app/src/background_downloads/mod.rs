//! Keeps downloads going while the app isn't on screen. Android freezes apps it can't see
//! unless they run a foreground service, so there is one for as long as the queue needs it.
//! Its notification shows the progress, if the user allowed notifications.

mod notification;

use std::sync::Arc;
use std::time::Duration;

use hoshi_core::auth::repository::AuthRepository;
use hoshi_core::downloads::types::{DownloadEvent, QueueActivity};
use hoshi_core::downloads::{DownloadQueue, DownloadService};
use hoshi_core::error::CoreResult;
use hoshi_core::AppState;
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::plugin::{Builder, PluginApi, PluginHandle, TauriPlugin};
use tauri::{async_runtime, AppHandle, Manager, Wry};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::Instant;
use tracing::{error, warn};

use notification::{Content, Labels, Notifier};

const PLUGIN_IDENTIFIER: &str = "com.ninelfx.hoshi";
/// Android ignores notifications that change more often than a few times per second.
const UPDATE_EVERY: Duration = Duration::from_secs(1);

struct DownloadsPlugin(PluginHandle<Wry>);

#[derive(Serialize)]
struct WatchArgs {
    channel: Channel<PhoneEvent>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum PhoneEvent {
    State { on_cellular: bool, in_background: bool },
    /// Buttons of the notification.
    Pause,
    CancelAll,
}

#[derive(Serialize)]
struct KeepAliveArgs {
    /// Run the service.
    on: bool,
    /// Keep the processor on while the screen is off.
    awake: bool,
    labels: Labels,
    /// Without the service, it's the last word on how it went.
    content: Option<Content>,
}

pub fn init() -> TauriPlugin<Wry> {
    Builder::new("downloads")
        .setup(|app, api: PluginApi<Wry, ()>| {
            let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "DownloadsPlugin")?;
            // Reports once before returning: the queue must not start on mobile data by mistake.
            let events = app.clone();
            let watch = WatchArgs { channel: Channel::new(move |body| on_phone_event(&events, body)) };
            if let Err(e) = handle.run_mobile_plugin::<serde_json::Value>("watch", watch) {
                error!(error = %e, "failed to watch the connection, downloads won't wait for Wi-Fi");
            }
            app.manage(DownloadsPlugin(handle));
            Ok(())
        })
        .build()
}

/// Call once the queue is running.
pub fn spawn(app: AppHandle, state: Arc<AppState>) {
    async_runtime::spawn(keep_alive(app, state));
}

fn on_phone_event(app: &AppHandle, body: InvokeResponseBody) -> tauri::Result<()> {
    let cancel = match body.deserialize()? {
        PhoneEvent::State { on_cellular, in_background } => {
            DownloadQueue::set_device_state(on_cellular, in_background);
            return Ok(());
        }
        PhoneEvent::Pause => false,
        PhoneEvent::CancelAll => true,
    };
    let Some(state) = app.try_state::<Arc<AppState>>().map(|s| s.inner().clone()) else { return Ok(()) };
    async_runtime::spawn(async move {
        if let Err(e) = stop_downloads(&state, cancel).await {
            error!(error = ?e, cancel, "failed to stop downloads from the notification");
        }
    });
    Ok(())
}

async fn stop_downloads(state: &AppState, cancel: bool) -> CoreResult<()> {
    let Some(user_id) = AuthRepository::get_active_user(&state.pool).await? else { return Ok(()) };
    if cancel {
        DownloadService::cancel_all(state, user_id).await
    } else {
        DownloadService::pause(state, user_id, None).await
    }
}

async fn keep_alive(app: AppHandle, state: Arc<AppState>) {
    let mut notifier = Notifier::new(app.clone(), state);
    let mut activity = DownloadQueue::subscribe_activity();
    let mut events = DownloadQueue::subscribe();
    let mut on = false;
    loop {
        let now = *activity.borrow_and_update();
        let was_on = std::mem::replace(&mut on, now != QueueActivity::Idle);
        if on || was_on {
            let args = KeepAliveArgs {
                on,
                awake: now == QueueActivity::Downloading,
                labels: notifier.labels(),
                content: if on { Some(notifier.running(now).await) } else { notifier.ended().await },
            };
            let plugin = app.state::<DownloadsPlugin>();
            if let Err(e) = plugin.0.run_mobile_plugin_async::<serde_json::Value>("keepAlive", args).await {
                warn!(error = %e, "failed to update the download service");
            }
        }

        let next_update = Instant::now() + UPDATE_EVERY;
        let progress = async {
            loop {
                match events.recv().await {
                    Ok(DownloadEvent::Progress { id, speed, .. }) => notifier.set_speed(id, speed),
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => std::future::pending().await,
                }
                if on {
                    break;
                }
            }
            tokio::time::sleep_until(next_update).await;
        };
        tokio::select! {
            changed = activity.changed() => if changed.is_err() { break },
            _ = progress => {}
        }
    }
}

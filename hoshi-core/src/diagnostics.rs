use std::sync::Once;

use libmpv2::Mpv;
use sysinfo::{CpuRefreshKind, System};
use tracing::info;

use crate::AppState;

/// `1.2.2 (a1b2c3d4e5)`, `-dirty` when core had uncommitted changes at build time.
pub fn core_version() -> String {
    format!("{} ({})", env!("CARGO_PKG_VERSION"), env!("HOSHI_CORE_COMMIT"))
}

/// `shell` lines (label, value) come first.
pub fn entries(state: &AppState, shell: &[(&str, String)]) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = shell.iter().map(|(l, v)| (l.to_string(), v.clone())).collect();
    lines.push(("core".into(), core_version()));
    lines.extend(system_lines().into_iter().map(|(l, v)| (l.to_string(), v)));
    lines.push(("headless".into(), if state.extension_manager.headless_available() { "available" } else { "unavailable" }.into()));
    lines.push(("extensions".into(), extensions_line(state)));
    lines
}

pub(crate) fn log_startup(state: &AppState, shell: &[(&str, String)]) {
    for (label, value) in entries(state, shell) {
        info!("{label:<10} {value}");
    }
}

fn system_lines() -> Vec<(&'static str, String)> {
    let unknown = || "unknown".to_string();
    let os = System::long_os_version().unwrap_or_else(|_| unknown());
    let kernel = System::kernel_version().unwrap_or_else(|_| unknown());
    let mut lines = vec![("os", format!("{os}, kernel {kernel}, {}", std::env::consts::ARCH))];

    #[cfg(target_os = "linux")]
    {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        let session = var("XDG_SESSION_TYPE").unwrap_or_else(unknown);
        let desktop = var("XDG_CURRENT_DESKTOP").unwrap_or_else(unknown);
        lines.push(("session", format!("{session}, {desktop}")));
    }

    match System::new() {
        Ok(mut sys) => {
            sys.refresh_cpu_list(CpuRefreshKind::nothing());
            sys.refresh_memory();
            let brand = sys.cpus().first().map(|c| c.brand().trim().to_string()).filter(|b| !b.is_empty());
            lines.push(("cpu", format!("{}, {} threads", brand.unwrap_or_else(unknown), sys.cpus().len())));
            lines.push(("memory", format!("{:.1} GiB", sys.total_memory() as f64 / (1u64 << 30) as f64)));
        }
        Err(_) => lines.push(("cpu", unknown())),
    }
    for gpu in gpus() {
        lines.push(("gpu", gpu));
    }
    lines
}

#[cfg(target_os = "linux")]
fn gpus() -> Vec<String> {
    let root = std::path::Path::new("/sys/class/drm");
    let Ok(dir) = std::fs::read_dir(root) else { return vec![] };
    let mut cards: Vec<String> = dir.filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.strip_prefix("card").is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    cards.sort();

    let ids = std::fs::read_to_string("/usr/share/hwdata/pci.ids")
        .or_else(|_| std::fs::read_to_string("/usr/share/misc/pci.ids"))
        .unwrap_or_default();
    let mut out = Vec::new();
    for card in cards {
        let dev = root.join(&card).join("device");
        let id = |f: &str| std::fs::read_to_string(dev.join(f)).ok()
            .map(|s| s.trim().trim_start_matches("0x").to_ascii_lowercase());
        let (Some(vendor), Some(device)) = (id("vendor"), id("device")) else { continue };
        let name = pci_name(&ids, &vendor, &device).unwrap_or_else(|| format!("{vendor}:{device}"));
        let line = match std::fs::read_link(dev.join("driver")).ok().and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())) {
            Some(driver) => format!("{name} ({driver})"),
            None => name,
        };
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn pci_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let short = |s: &str| match (s.find('['), s.rfind(']')) {
        (Some(a), Some(b)) if a < b => s[a + 1..b].to_string(),
        _ => s.to_string(),
    };
    let mut lines = ids.lines().skip_while(|l| !l.starts_with(&format!("{vendor}  ")));
    let vendor_name = lines.next()?[vendor.len()..].trim();
    let vendor_name = if vendor_name.contains('[') { short(vendor_name) } else { vendor_name.split_whitespace().next()?.to_string() };
    let device_name = lines
        .take_while(|l| l.starts_with('\t') || l.starts_with('#') || l.is_empty())
        .find_map(|l| l.strip_prefix('\t')?.strip_prefix(&format!("{device}  ")))?;
    Some(format!("{vendor_name} {}", short(device_name.trim())))
}

#[cfg(windows)]
fn gpus() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return vec![] };
    let mut out = Vec::new();
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else { continue };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        out.push(String::from_utf16_lossy(&desc.Description[..len]));
    }
    out
}

#[cfg(not(any(target_os = "linux", windows)))]
fn gpus() -> Vec<String> {
    Vec::new()
}

fn extensions_line(state: &AppState) -> String {
    let mut exts: Vec<String> = state.extension_manager.list_extensions().into_iter()
        .map(|e| format!("{} {}", e.name, e.version))
        .collect();
    exts.sort();
    if exts.is_empty() {
        return "none".into();
    }
    format!("{}: {}", exts.len(), exts.join(", "))
}

/// mpv is loaded on first playback, so its versions are logged then, once per run.
pub(crate) fn log_mpv_once(mpv: &Mpv) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let get = |p: &str| mpv.get_property::<String>(p).unwrap_or_else(|_| "unknown".into());
        info!(mpv = %get("mpv-version"), ffmpeg = %get("ffmpeg-version"), "mpv loaded");
    });
}

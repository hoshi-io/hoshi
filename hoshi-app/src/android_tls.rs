use std::sync::OnceLock;

use jni::objects::{JClass, JObject};
use jni::JNIEnv;
use tracing::{error, info};

// Logging isn't set up yet when MainActivity calls in, so the result is logged from setup.
static RESULT: OnceLock<Result<(), String>> = OnceLock::new();

pub fn log_status() {
    match RESULT.get() {
        Some(Ok(())) => info!("TLS platform verifier initialized"),
        Some(Err(e)) => error!(error = %e, "Failed to initialize the TLS platform verifier"),
        None => error!("TLS platform verifier was never initialized (MainActivity.initTls not called)"),
    }
}

/// Without getrandom (kernels before 3.17), aws-lc waits for 256 bits of entropy, which some
/// devices never reach, so no request ever starts. ring doesn't wait for that much.
fn use_ring_on_old_kernels() {
    let missing = unsafe { libc::syscall(libc::SYS_getrandom, std::ptr::null_mut::<u8>(), 0usize, 0u32) } < 0
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOSYS);
    if missing {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

/// Called from `MainActivity.onCreate`, before any Rust code runs. reqwest and librqbit verify
/// HTTPS through Android's trust store (rustls-platform-verifier), which panics on the first
/// handshake unless it was given a context. Repeated calls are no-ops.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_ninelfx_hoshi_MainActivity_initTls<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    use_ring_on_old_kernels();
    let result = rustls_platform_verifier::android::init_with_env(&mut env, context).map_err(|e| e.to_string());
    let _ = RESULT.set(result);
}

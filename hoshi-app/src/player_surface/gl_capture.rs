//! Screenshots for the render-API platforms (Linux, macOS).

use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hoshi_core::error::CoreError;
use hoshi_core::player::frame::RgbImage;
use hoshi_core::AppState;
use libmpv2::render::RenderContext;
use tokio::sync::oneshot;

struct Request {
    width: i32,
    height: i32,
    reply: oneshot::Sender<Option<Vec<u8>>>,
}

static PENDING: Mutex<Option<Request>> = Mutex::new(None);
/// Asks the platform's main thread to run a render pass; set when the render context exists.
static WAKE: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

pub fn set_wake(f: Option<Box<dyn Fn() + Send>>) {
    *WAKE.lock().unwrap() = f;
}

fn failed(e: impl std::fmt::Debug) -> CoreError {
    tracing::error!(error = ?e, "gl screenshot failed");
    CoreError::Internal("error.playback.screenshot_failed".into())
}

/// Current frame at video resolution as RGB.
pub async fn capture(state: &Arc<AppState>, with_subs: bool) -> Result<RgbImage, CoreError> {
    let mpv = state.playback.mpv_handle().await?;
    let w = mpv.get_property::<i64>("dwidth").map_err(failed)? as i32;
    let h = mpv.get_property::<i64>("dheight").map_err(failed)? as i32;
    if w <= 0 || h <= 0 {
        return Err(failed("no video size"));
    }

    let restore_subs = if !with_subs {
        let visible = mpv.get_property::<bool>("sub-visibility").unwrap_or(true);
        if visible { let _ = mpv.set_property("sub-visibility", false); }
        visible
    } else {
        false
    };

    let (reply, rx) = oneshot::channel();
    *PENDING.lock().unwrap() = Some(Request { width: w, height: h, reply });
    if let Some(wake) = WAKE.lock().unwrap().as_ref() { wake(); }

    let result = tokio::time::timeout(Duration::from_secs(3), rx).await;
    PENDING.lock().unwrap().take();
    if restore_subs { let _ = mpv.set_property("sub-visibility", true); }

    let rgba = result.map_err(failed)?.map_err(failed)?.ok_or("readback failed").map_err(failed)?;
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    RgbImage::from_raw(w as u32, h as u32, rgb).ok_or("bad buffer").map_err(failed)
}

/// Call from the render callback with the GL context current, before the normal render.
/// `screen_fbo` is rebound afterwards.
pub fn service(ctx: &RenderContext<'static>, gpa: impl Fn(&str) -> *mut c_void, screen_fbo: i32) {
    let Some(req) = PENDING.lock().unwrap().take() else { return };
    let pixels = unsafe { readback(ctx, &gpa, req.width, req.height, screen_fbo) };
    let _ = req.reply.send(pixels);
}

const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_RGBA: u32 = 0x1908;
const GL_RGBA8: i32 = 0x8058;
const GL_UNSIGNED_BYTE: u32 = 0x1401;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_LINEAR: i32 = 0x2601;
const GL_PACK_ALIGNMENT: u32 = 0x0D05;

unsafe fn readback(
    ctx: &RenderContext<'static>,
    gpa: &impl Fn(&str) -> *mut c_void,
    w: i32,
    h: i32,
    screen_fbo: i32,
) -> Option<Vec<u8>> {
    macro_rules! gl {
        ($name:literal, $ty:ty) => {{
            let p = gpa($name);
            if p.is_null() { tracing::warn!(func = $name, "gl screenshot: missing GL function"); return None; }
            unsafe { std::mem::transmute::<*mut c_void, $ty>(p) }
        }};
    }
    let gen_textures = gl!("glGenTextures", extern "C" fn(i32, *mut u32));
    let bind_texture = gl!("glBindTexture", extern "C" fn(u32, u32));
    let tex_image_2d = gl!("glTexImage2D", extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void));
    let tex_parameteri = gl!("glTexParameteri", extern "C" fn(u32, u32, i32));
    let delete_textures = gl!("glDeleteTextures", extern "C" fn(i32, *const u32));
    let gen_framebuffers = gl!("glGenFramebuffers", extern "C" fn(i32, *mut u32));
    let bind_framebuffer = gl!("glBindFramebuffer", extern "C" fn(u32, u32));
    let framebuffer_texture_2d = gl!("glFramebufferTexture2D", extern "C" fn(u32, u32, u32, u32, i32));
    let check_framebuffer_status = gl!("glCheckFramebufferStatus", extern "C" fn(u32) -> u32);
    let delete_framebuffers = gl!("glDeleteFramebuffers", extern "C" fn(i32, *const u32));
    let pixel_storei = gl!("glPixelStorei", extern "C" fn(u32, i32));
    let read_pixels = gl!("glReadPixels", extern "C" fn(i32, i32, i32, i32, u32, u32, *mut c_void));

    let (mut tex, mut fbo) = (0u32, 0u32);
    gen_textures(1, &mut tex);
    bind_texture(GL_TEXTURE_2D, tex);
    tex_image_2d(GL_TEXTURE_2D, 0, GL_RGBA8, w, h, 0, GL_RGBA, GL_UNSIGNED_BYTE, std::ptr::null());
    tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    bind_texture(GL_TEXTURE_2D, 0);

    gen_framebuffers(1, &mut fbo);
    bind_framebuffer(GL_FRAMEBUFFER, fbo);
    framebuffer_texture_2d(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, tex, 0);

    let mut out = None;
    if check_framebuffer_status(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE {
        // Not flipped: an FBO's row 0 is then the image's top row, which is what readback wants.
        match ctx.render::<()>(fbo as i32, w, h, false) {
            Ok(()) => {
                bind_framebuffer(GL_FRAMEBUFFER, fbo);
                pixel_storei(GL_PACK_ALIGNMENT, 1);
                let mut buf = vec![0u8; w as usize * h as usize * 4];
                read_pixels(0, 0, w, h, GL_RGBA, GL_UNSIGNED_BYTE, buf.as_mut_ptr().cast());
                out = Some(buf);
            }
            Err(e) => tracing::warn!(error = ?e, "gl screenshot: offscreen render failed"),
        }
    } else {
        tracing::warn!("gl screenshot: framebuffer incomplete");
    }

    bind_framebuffer(GL_FRAMEBUFFER, screen_fbo as u32);
    delete_framebuffers(1, &fbo);
    delete_textures(1, &tex);
    out
}

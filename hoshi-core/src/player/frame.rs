pub use image::RgbImage;
use libmpv2::Mpv;

/// Grabs the current frame via `screenshot-raw` and converts it in Rust, so it
/// works on builds whose ffmpeg can't encode images (Android).
/// `mode` is mpv's screenshot flag: "subtitles" or "video".
pub fn screenshot_raw(mpv: &Mpv, mode: &str) -> Option<RgbImage> {
    use libmpv2_sys as sys;
    use std::ffi::{CStr, CString};

    let (w, h, stride, data) = unsafe {
        let c0 = CString::new("screenshot-raw").ok()?;
        let c1 = CString::new(mode).ok()?;
        let mut args = [c0.as_ptr(), c1.as_ptr(), std::ptr::null()];
        let mut res: sys::mpv_node = std::mem::zeroed();
        if sys::mpv_command_ret(mpv.ctx.as_ptr(), args.as_mut_ptr(), &mut res) < 0 {
            return None;
        }
        let parsed = (|| {
            if res.format != sys::mpv_format_MPV_FORMAT_NODE_MAP { return None; }
            let list = &*res.u.list;
            let (mut w, mut h, mut stride, mut data) = (0i64, 0i64, 0i64, None);
            for i in 0..list.num as usize {
                let key = CStr::from_ptr(*list.keys.add(i)).to_str().ok()?;
                let v = &*list.values.add(i);
                match key {
                    "w" => w = v.u.int64,
                    "h" => h = v.u.int64,
                    "stride" => stride = v.u.int64,
                    "data" => {
                        let ba = &*v.u.ba;
                        data = Some(std::slice::from_raw_parts(ba.data as *const u8, ba.size).to_vec());
                    }
                    _ => {}
                }
            }
            Some((w as u32, h as u32, stride as usize, data?))
        })();
        sys::mpv_free_node_contents(&mut res);
        parsed?
    };

    // mpv's default raw format is bgr0, with a stride that may exceed w*4.
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for y in 0..h as usize {
        let row = data.get(y * stride..y * stride + w as usize * 4)?;
        for px in row.chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    RgbImage::from_raw(w, h, rgb)
}

pub fn encode_jpeg(img: &RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality)
        .encode_image(img)
        .ok()?;
    Some(buf)
}

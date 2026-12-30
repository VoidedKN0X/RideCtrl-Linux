// SPDX-License-Identifier: GPL-3.0-only
//! The phone's camera through GStreamer (PipeWire's libcamera nodes on postmarketOS), for "Camera"
//! next to a photo strip (Android hands this to the camera app): live frames for the preview, and
//! the latest full frame when the shutter is pressed.

use std::sync::{Arc, Mutex};

use gst::prelude::*;
use gtk::gdk::prelude::TextureExt;

use crate::data::photos::Rgba;

pub struct Camera {
    pipeline: gst::Pipeline,
    pub latest: Arc<Mutex<Option<Arc<Rgba>>>>,
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// The back camera's source element: the PipeWire device called "Main Camera" (or the first
/// camera), then libcamera or V4L2 directly; with how far its frames must be turned.
fn source() -> Option<(gst::Element, i32)> {
    gst::init().ok()?;
    let mon = gst::DeviceMonitor::new();
    mon.add_filter(Some("Video/Source"), None);
    if mon.start().is_ok() {
        let devices = mon.devices();
        mon.stop();
        let pick = devices.iter().find(|d| {
            let n = d.display_name().to_lowercase();
            n.contains("main") || n.contains("back") || n.contains("rear")
        });
        if let Some(d) = pick.or(devices.iter().next()) {
            let rot = d.properties().and_then(|p| p.get::<i32>("api.libcamera.rotation").ok().or_else(|| p.get::<String>("api.libcamera.rotation").ok().and_then(|s| s.parse().ok()))).unwrap_or(0);
            if let Ok(e) = d.create_element(None) {
                return Some((e, rot));
            }
        }
    }
    ["libcamerasrc", "v4l2src"].iter().find_map(|n| gst::ElementFactory::make(n).build().ok()).map(|e| (e, 0))
}

fn rotate(img: Rgba, deg: i32) -> Rgba {
    // EXIF orientation numbers: 6 = 90° clockwise, 3 = 180°, 8 = 270°.
    let o = match deg.rem_euclid(360) {
        90 => 6,
        180 => 3,
        270 => 8,
        _ => 1,
    };
    crate::data::photos::orient(img, o)
}

/// Starts the camera at about [width]×[height]. Every frame goes to [on_frame] (a small copy for
/// the screen) on the streaming thread. For checking without a camera, RIDECTRL_CAM_FILE uses a
/// picture as the camera.
pub fn start(width: i32, height: i32, on_frame: impl Fn(Arc<Rgba>) + Send + Sync + 'static) -> Option<Camera> {
    let on_frame = Arc::new(on_frame);
    if let Ok(f) = crate::hook!("RIDECTRL_CAM_FILE") {
        gst::init().ok()?;
        let bytes = std::fs::read(f).ok().filter(|b| crate::picsize::opens(b, crate::picsize::OWN))?;
        let tex = gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from(&bytes)).ok()?;
        let mut dl = gtk::gdk::TextureDownloader::new(&tex);
        dl.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
        let (b, stride) = dl.download_bytes();
        let (w, h) = (tex.width() as usize, tex.height() as usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            px[y * w * 4..(y + 1) * w * 4].copy_from_slice(&b[y * stride..y * stride + w * 4]);
        }
        let img = Arc::new(Rgba { w, h, px });
        let latest = Arc::new(Mutex::new(Some(img.clone())));
        let weak = Arc::downgrade(&latest);
        let small = Arc::new(crate::data::photos::scale_down(&img, 960).unwrap_or(Rgba { w: img.w, h: img.h, px: img.px.clone() }));
        std::thread::spawn(move || {
            while weak.upgrade().is_some() {
                on_frame(small.clone());
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        return Some(Camera { pipeline: gst::Pipeline::new(), latest });
    }
    for sized in [true, false] {
        let (src, rotation) = source()?;
        let pipeline = gst::Pipeline::new();
        let conv = gst::ElementFactory::make("videoconvert").build().ok()?;
        let caps = if sized {
            gst::Caps::builder("video/x-raw").field("format", "RGBA").field("width", width).field("height", height).build()
        } else {
            gst::Caps::builder("video/x-raw").field("format", "RGBA").build()
        };
        let sink = gst_app::AppSink::builder().caps(&caps).max_buffers(1).drop(true).sync(false).build();
        let chain: Vec<gst::Element> = vec![src.clone(), conv.clone(), sink.clone().upcast()];
        if pipeline.add_many(&chain).is_err() || gst::Element::link_many(&chain).is_err() {
            continue;
        }
        let latest: Arc<Mutex<Option<Arc<Rgba>>>> = Arc::new(Mutex::new(None));
        let l2 = latest.clone();
        let on_frame = on_frame.clone();
        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    let caps = sample.caps().ok_or(gst::FlowError::Error)?;
                    let st = caps.structure(0).ok_or(gst::FlowError::Error)?;
                    let w = st.get::<i32>("width").map_err(|_| gst::FlowError::Error)? as usize;
                    let h = st.get::<i32>("height").map_err(|_| gst::FlowError::Error)? as usize;
                    let buf = sample.buffer().ok_or(gst::FlowError::Error)?;
                    let map = buf.map_readable().map_err(|_| gst::FlowError::Error)?;
                    let data = map.as_slice();
                    let stride = if h > 0 { data.len() / h } else { w * 4 };
                    let mut px = vec![0u8; w * h * 4];
                    for y in 0..h {
                        let s = y * stride;
                        if s + w * 4 <= data.len() {
                            px[y * w * 4..(y + 1) * w * 4].copy_from_slice(&data[s..s + w * 4]);
                        }
                    }
                    for a in px.as_chunks_mut::<4>().0 {
                        a[3] = 255;
                    }
                    let img = rotate(Rgba { w, h, px }, rotation);
                    let small = crate::data::photos::scale_down(&img, 960);
                    let img = Arc::new(img);
                    if let Ok(mut l) = l2.lock() {
                        *l = Some(img.clone());
                    }
                    on_frame(small.map(Arc::new).unwrap_or(img));
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        if pipeline.set_state(gst::State::Playing).is_err() {
            let _ = pipeline.set_state(gst::State::Null);
            continue;
        }
        let (r, _, _) = pipeline.state(gst::ClockTime::from_seconds(6));
        if r.is_err() {
            let _ = pipeline.set_state(gst::State::Null);
            continue;
        }
        return Some(Camera { pipeline, latest });
    }
    None
}

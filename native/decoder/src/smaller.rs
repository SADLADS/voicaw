//! Pictures made smaller by the graphics card that decoded them. Taking whole ones back from it, to make
//! them smaller here, is most of the work of a big video.
//!
//! VAAPI only: `scale_d3d11`, FFmpeg's for Windows, also takes in the rows below the picture that many
//! videos have.

use rsmpeg::avfilter::{AVFilter, AVFilterContextMut, AVFilterGraph};
use rsmpeg::avutil::AVFrame;
use rsmpeg::ffi;
use voicaw_video::Size;

pub struct Smaller {
    filters: AVFilterGraph,
    /// What it was made for: a video can change halfway.
    made_for: (Size, Size, *mut u8),
}

fn made_for(frame: &AVFrame, to: Size) -> Option<(Size, Size, *mut u8)> {
    #[allow(unsafe_code)]
    // SAFETY: it's the frame's own, or null.
    let frames = unsafe { frame.hw_frames_ctx.as_ref() }?.data;
    Some((Size { width: frame.width as u32, height: frame.height as u32 }, to, frames))
}

impl Smaller {
    fn new(frame: &AVFrame, to: Size) -> Option<Self> {
        let filters = AVFilterGraph::new();
        {
            let mut from = source(&filters, frame)?;
            let how = format!("w={}:h={}:mode=hq", to.width, to.height);
            let how = std::ffi::CString::new(how).ok()?;
            let create = |filter, name, how| {
                filters.create_filter_context(&*AVFilter::get_by_name(filter)?, name, how).ok()
            };
            let mut scale = create(c"scale_vaapi", c"scale", Some(&*how))?;
            let mut out = create(c"buffersink", c"out", None)?;
            from.link(0, &mut scale, 0).ok()?;
            scale.link(0, &mut out, 0).ok()?;
        }
        filters.config().ok()?;
        Some(Self { filters, made_for: made_for(frame, to)? })
    }

    /// Still in the graphics card. `kept` is for the next one.
    pub fn scale(kept: &mut Option<Self>, frame: &AVFrame, to: Size) -> Option<AVFrame> {
        let wanted = made_for(frame, to)?;
        if kept.as_ref().is_none_or(|kept| kept.made_for != wanted) {
            *kept = Some(Self::new(frame, to)?);
        }
        let filters = &kept.as_ref()?.filters;
        filters.get_filter(c"in")?.buffersrc_add_frame(Some(frame.clone()), None).ok()?;
        filters.get_filter(c"out")?.buffersink_get_frame(None).ok()
    }
}

/// Where the filters get their frames.
#[allow(unsafe_code)]
fn source<'a>(filters: &'a AVFilterGraph, frame: &AVFrame) -> Option<AVFilterContextMut<'a>> {
    let buffer = AVFilter::get_by_name(c"buffer")?;
    // SAFETY: `filters` keeps the filter as long as it's there itself. What it's told is allocated and freed
    // by FFmpeg, which takes a reference of its own to the graphics card's frames.
    unsafe {
        let filter = ffi::avfilter_graph_alloc_filter(
            filters.as_ptr().cast_mut(),
            buffer.as_ptr(),
            c"in".as_ptr(),
        );
        let mut filter = AVFilterContextMut::from_raw(std::ptr::NonNull::new(filter)?);
        let told = ffi::av_buffersrc_parameters_alloc();
        let to_tell = told.as_mut()?;
        to_tell.format = frame.format;
        to_tell.width = frame.width;
        to_tell.height = frame.height;
        to_tell.time_base = ffi::AVRational { num: 1, den: 1 };
        to_tell.color_space = frame.colorspace;
        to_tell.color_range = frame.color_range;
        to_tell.hw_frames_ctx = frame.hw_frames_ctx;
        let set = ffi::av_buffersrc_parameters_set(filter.as_mut_ptr(), told);
        ffi::av_free(told.cast());
        if set < 0 {
            return None;
        }
        filter.init_str(None).ok()?;
        Some(filter)
    }
}

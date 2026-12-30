//! Saves the wrapped film as a real 1080 x 1920 H.264 MP4 on Windows.
//!
//! The frames come from the same CPU renderer the in-app player uses
//! (`wrapped_render::render_frame`), drawn one by one at 30 frames per second
//! and written through Windows Media Foundation's built-in H.264 encoder and
//! MP4 sink writer. Nothing leaves the PC and no extra encoder is shipped.

use std::path::Path;
use std::sync::atomic::AtomicU32;

use crate::wrapped::WrappedData;

pub fn video_supported() -> bool {
    cfg!(windows)
}

#[cfg(not(windows))]
pub fn save_mp4(
    _data: &WrappedData,
    _path: &Path,
    _progress: &AtomicU32,
    _tick: &(dyn Fn() + Sync),
) -> Result<(), String> {
    Err("Video export is only available on Windows in this app.".into())
}

#[cfg(windows)]
pub fn save_mp4(
    data: &WrappedData,
    path: &Path,
    progress: &AtomicU32,
    tick: &(dyn Fn() + Sync),
) -> Result<(), String> {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    let result = unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED);
        let com_ready = com.is_ok();
        let result = encode(data, path, progress, tick);
        if com_ready {
            CoUninitialize();
        }
        result
    };
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}

#[cfg(windows)]
fn encode(
    data: &WrappedData,
    path: &Path,
    progress: &AtomicU32,
    tick: &(dyn Fn() + Sync),
) -> Result<(), String> {
    use std::sync::atomic::Ordering;

    use windows::core::HSTRING;
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, IMFByteStream, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
        MFCreateSinkWriterFromURL, MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_H264,
        MFVideoFormat_RGB32, MFVideoInterlace_Progressive, MFSTARTUP_FULL, MF_MT_AVG_BITRATE,
        MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
        MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE, MF_VERSION,
    };

    use crate::wrapped::{WRAPPED_DURATION, WRAPPED_FPS};
    use crate::wrapped_render::{render_frame, STAGE_HEIGHT, STAGE_WIDTH};

    const BITRATE: u32 = 6_000_000;
    let width = STAGE_WIDTH;
    let height = STAGE_HEIGHT;
    let fps = WRAPPED_FPS;
    let total_frames = (WRAPPED_DURATION * fps as f32).round() as u32;

    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
            .map_err(|err| format!("Media Foundation did not start: {err}"))?;
        let result = (|| -> Result<(), String> {
            let url = HSTRING::from(path.as_os_str());
            let writer =
                MFCreateSinkWriterFromURL(&url, None::<&IMFByteStream>, None::<&IMFAttributes>)
                    .map_err(|err| format!("Could not create the video file: {err}"))?;

            let output = MFCreateMediaType().map_err(|err| format!("Media type failed: {err}"))?;
            output
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|_| output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264))
                .and_then(|_| output.SetUINT32(&MF_MT_AVG_BITRATE, BITRATE))
                .and_then(|_| {
                    output.SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)
                })
                .and_then(|_| output.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1))
                .and_then(|_| output.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1))
                .and_then(|_| {
                    output.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                })
                .map_err(|err| format!("Could not set the video format: {err}"))?;
            let stream = writer
                .AddStream(&output)
                .map_err(|err| format!("Could not add the video stream: {err}"))?;

            // The renderer gives RGBA rows top to bottom; Media Foundation's
            // RGB32 input is BGRA in memory with a negative stride for
            // top-down rows.
            let input = MFCreateMediaType().map_err(|err| format!("Media type failed: {err}"))?;
            input
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .and_then(|_| input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32))
                .and_then(|_| {
                    input.SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)
                })
                .and_then(|_| input.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1))
                .and_then(|_| input.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1))
                .and_then(|_| {
                    input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                })
                .and_then(|_| input.SetUINT32(&MF_MT_DEFAULT_STRIDE, width * 4))
                .map_err(|err| format!("Could not set the frame format: {err}"))?;
            writer
                .SetInputMediaType(stream, &input, None::<&IMFAttributes>)
                .map_err(|err| format!("The encoder refused the frame format: {err}"))?;
            writer
                .BeginWriting()
                .map_err(|err| format!("Could not start writing the video: {err}"))?;

            let frame_bytes = width * height * 4;
            let duration_hns = 10_000_000 / fps as i64;
            let mut bgra = vec![0u8; frame_bytes as usize];
            for index in 0..total_frames {
                let t = index as f32 / fps as f32;
                let pixmap = render_frame(data, t, 1.0);
                let rgba = pixmap.data();
                if rgba.len() != bgra.len() {
                    return Err("The frame size did not match the video frame.".into());
                }
                // The sink writer's RGB32 input takes rows top to bottom.
                let row_bytes = (width * 4) as usize;
                for y in 0..height as usize {
                    let src = &rgba[y * row_bytes..(y + 1) * row_bytes];
                    let dst_row = &mut bgra[y * row_bytes..(y + 1) * row_bytes];
                    for (s, d) in src
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
                    {
                        d[0] = s[2];
                        d[1] = s[1];
                        d[2] = s[0];
                        d[3] = 255;
                    }
                }
                let buffer = MFCreateMemoryBuffer(frame_bytes)
                    .map_err(|err| format!("Could not allocate a frame: {err}"))?;
                {
                    let mut ptr: *mut u8 = std::ptr::null_mut();
                    buffer
                        .Lock(&mut ptr, None, None)
                        .map_err(|err| format!("Could not lock a frame: {err}"))?;
                    if ptr.is_null() {
                        return Err("Could not write a frame.".into());
                    }
                    std::ptr::copy_nonoverlapping(bgra.as_ptr(), ptr, bgra.len());
                    buffer
                        .Unlock()
                        .map_err(|err| format!("Could not unlock a frame: {err}"))?;
                }
                buffer
                    .SetCurrentLength(frame_bytes)
                    .map_err(|err| format!("Could not size a frame: {err}"))?;
                let sample =
                    MFCreateSample().map_err(|err| format!("Could not create a frame: {err}"))?;
                sample
                    .AddBuffer(&buffer)
                    .map_err(|err| format!("Could not attach a frame: {err}"))?;
                sample
                    .SetSampleTime(index as i64 * duration_hns)
                    .map_err(|err| format!("Could not time a frame: {err}"))?;
                sample
                    .SetSampleDuration(duration_hns)
                    .map_err(|err| format!("Could not time a frame: {err}"))?;
                writer
                    .WriteSample(stream, &sample)
                    .map_err(|err| format!("Could not write a frame: {err}"))?;
                if index % 8 == 0 {
                    progress.store((index + 1) * 1000 / total_frames.max(1), Ordering::Relaxed);
                    tick();
                }
            }
            writer
                .Finalize()
                .map_err(|err| format!("Could not finish the video file: {err}"))?;
            Ok(())
        })();
        let _ = MFShutdown();
        progress.store(1000, Ordering::Relaxed);
        tick();
        result
    }
}

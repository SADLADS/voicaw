//! Throwaway: can native Rust join today's end-to-end encrypted calls?
//! Shares this screen into a LiveKit room and reports the video it gets back (see call.mjs).
//!   voicaw-native-call-test <url> <token> <key, 64 hex digits> <seconds>
use std::{
    sync::{Arc, atomic::{AtomicU64, Ordering::Relaxed}},
    time::{Duration, Instant},
};

use futures::StreamExt;
use livekit::{
    e2ee::{
        E2eeOptions, EncryptionType,
        key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions},
    },
    options::{TrackPublishOptions, VideoCodec},
    prelude::*,
    webrtc::{
        desktop_capturer::{DesktopCaptureSourceType, DesktopCapturer, DesktopCapturerOptions},
        native::yuv_helper,
        prelude::*,
        video_source::native::NativeVideoSource,
        video_stream::native::NativeVideoStream,
    },
};

const WIDTH: u32 = 1600;
const HEIGHT: u32 = 1000;

fn share_screen(source: NativeVideoSource, sent: Arc<AtomicU64>, stop: Instant) {
    let mut options = DesktopCapturerOptions::new(DesktopCaptureSourceType::Screen);
    options.set_include_cursor(true);
    let mut capturer = DesktopCapturer::new(options).expect("a screen capturer");
    let screen = capturer.get_source_list().into_iter().next();
    println!("screens found: {}", capturer.get_source_list().len());
    capturer.start_capture(screen, move |frame| {
        let Ok(frame) = frame else { return };
        let (w, h) = (frame.width(), frame.height());
        let mut buffer = I420Buffer::new(w as u32, h as u32);
        let (sy, su, sv) = buffer.strides();
        let (y, u, v) = buffer.data_mut();
        yuv_helper::argb_to_i420(frame.data(), frame.stride(), y, sy, u, su, v, sv, w, h);
        source.capture_frame(&VideoFrame::new(VideoRotation::VideoRotation0, buffer));
        sent.fetch_add(1, Relaxed);
    });
    while Instant::now() < stop {
        let next = Instant::now() + Duration::from_millis(33);
        capturer.capture_frame();
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, url, token, key, seconds] = &args[..] else { panic!("url token key seconds") };
    let key: Vec<u8> = (0..key.len()).step_by(2)
        .map(|i| u8::from_str_radix(&key[i..i + 2], 16).expect("hex"))
        .collect();
    let stop = Instant::now() + Duration::from_secs(seconds.parse().expect("seconds"));

    // HKDF is what the JavaScript library uses for a raw key, as voiceClient.js gives it.
    let key_provider = KeyProvider::with_shared_key(
        KeyProviderOptions {
            key_derivation_algorithm: KeyDerivationAlgorithm::HKDF,
            ..Default::default()
        },
        key,
    );
    let mut options = RoomOptions::default();
    options.encryption = Some(E2eeOptions { encryption_type: EncryptionType::Gcm, key_provider });
    let (room, mut events) = Room::connect(url, token, options).await.expect("joined");
    println!("joined");

    let source = NativeVideoSource::new(VideoResolution { width: WIDTH, height: HEIGHT }, true);
    let track = LocalVideoTrack::create_video_track("screen", RtcVideoSource::Native(source.clone()));
    room.local_participant()
        .publish_track(
            LocalTrack::Video(track),
            TrackPublishOptions {
                source: TrackSource::Screenshare,
                video_codec: VideoCodec::VP8,
                simulcast: false,
                ..Default::default()
            },
        )
        .await
        .expect("published");
    let sent = Arc::new(AtomicU64::new(0));
    let capture = std::thread::spawn({
        let sent = sent.clone();
        move || share_screen(source, sent, stop)
    });

    let deadline = tokio::time::sleep_until(stop.into());
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = events.recv() => match event {
                Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Video(track), .. }) => {
                    tokio::spawn(async move {
                        let mut stream = NativeVideoStream::new(track.rtc_track());
                        let mut count = 0u32;
                        while let Some(frame) = stream.next().await {
                            count += 1;
                            if count % 30 == 1 {
                                let i420 = frame.buffer.to_i420();
                                let (y, u, v) = i420.data();
                                let mid = |p: &[u8]| p[p.len() / 2];
                                println!("received frame {count}: {}x{}, middle colour y={} u={} v={}",
                                    i420.width(), i420.height(), mid(y), mid(u), mid(v));
                            }
                        }
                    });
                }
                Some(RoomEvent::E2eeStateChanged { state, .. }) => println!("encryption: {state:?}"),
                Some(_) => {}
                None => break,
            },
        }
    }
    capture.join().ok();
    let pss = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    println!("frames sent: {}; {}", sent.load(Relaxed),
        pss.lines().find(|l| l.starts_with("Pss:")).unwrap_or(""));
    room.close().await.ok();
}

//! A video in a window, for compare/video.mjs, compare/video.py and bench.py: a file, and if it's
//! encrypted its key, nonce and size. VOICAW_SLOW: thousandths of a second each part of it takes to download.

// What they read.
#![allow(clippy::print_stdout)]

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::RangeInclusive;
use std::sync::Arc;
use std::time::Duration;
use std::{env, thread};

use gpui::{
    App, Context, Entity, FocusHandle, KeyDownEvent, Render, TitlebarOptions, Window,
    WindowOptions, div, prelude::*, px,
};
use voicaw_app::{
    named::Named,
    ui::colour,
    video::{Opens, VideoView, decoder},
};
use voicaw_client::attachment::{Opener, Reader, Stream};
use voicaw_client::theme::Theme;
use voicaw_video::Video;

struct Page {
    video: Entity<VideoView>,
    big: bool,
    focus: FocusHandle,
}

impl Page {
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let status = self.video.read(cx).status();
        let to = match event.keystroke.key.as_str() {
            "space" => {
                return self.video.update(cx, |video, cx| match status.playing {
                    true => video.pause(cx),
                    false => video.play(cx),
                });
            }
            "left" => status.at.saturating_sub(Duration::from_millis(500)),
            "right" => status.at + Duration::from_millis(500),
            "home" => Duration::ZERO,
            "f" => {
                self.big = !self.big;
                return cx.notify();
            }
            _ => return println!("{status:?}"),
        };
        self.video.update(cx, |video, cx| video.seek(to, cx));
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = div().named("video").child(self.video.clone());
        div()
            .size_full()
            .bg(colour(Theme::default().colours().bg_base))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(if self.big { place.size_full() } else { place.w(px(420.)).h(px(236.)) })
    }
}

fn main() {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let slow = env::var("VOICAW_SLOW").ok().and_then(|slow| slow.parse().ok()).unwrap_or(0);
    let source = move || -> io::Result<Box<dyn Stream>> {
        let mut file = File::open(&arguments[0])?;
        let [_, key, nonce, size] = &arguments[..] else { return Ok(Box::new(file)) };
        let size = size.parse().map_err(io::Error::other)?;
        let opener = Opener::new(key, nonce, size).map_err(io::Error::other)?;
        Ok(Box::new(Reader::new(opener, move |part: RangeInclusive<u64>| {
            thread::sleep(Duration::from_millis(slow));
            println!("downloads {part:?}");
            file.seek(SeekFrom::Start(*part.start()))?;
            let mut bytes = vec![0; (part.end() - part.start() + 1) as usize];
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        })))
    };
    gpui_platform::application().run(move |cx: &mut App| {
        let options = WindowOptions {
            // As the app's.
            inactive_frame_interval: None,
            titlebar: Some(TitlebarOptions { title: Some("Voicaw".into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            // Examples are in a folder beside it.
            let decoder = decoder().expect("where this is");
            let name = decoder.file_name().expect("its name");
            let decoder = decoder.parent().expect("its folder").with_file_name(name);
            let opens: Opens = Arc::new(move |card, _| {
                let source = source().map_err(voicaw_video::Error::File)?;
                Video::open(&decoder, source, card)
            });
            let video = cx.new(|cx| VideoView::new(opens, cx));
            // Paused at its beginning.
            video.update(cx, |video, cx| video.seek(Duration::ZERO, cx));
            cx.new(|_| Page { video, big: false, focus })
        })
        .detach_and_log_err(cx);
    });
}

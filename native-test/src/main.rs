//! Throwaway: a native Voicaw-like chat window, to measure against the Electron app.
//! No account, no network: made-up messages only.
//!   voicaw-native-test                 the window, to try by hand
//!   VOICAW_BENCH=1 voicaw-native-test  times ten seconds of scrolling (xinput.py), prints timings and memory, quits
//!   The "Scroll test" button does the same without xinput.py and shows the result.
//!   VOICAW_MESSAGES=10000              how many messages
#![cfg_attr(windows, windows_subsystem = "windows")]

mod messages;

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, Entity, FollowMode, ListAlignment, ListState, Render,
    SharedString, Subscription, Window, WindowBounds, WindowOptions, div, img, list, prelude::*,
    px, rgb, size,
};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{InputEvent, Textarea, TextareaState},
    text::TextView,
};
use messages::Message;

struct Bench {
    started: Instant,
    last: Instant,
    frames: Vec<Duration>,
}

struct Chat {
    messages: Vec<Message>,
    list: ListState,
    input: Entity<TextareaState>,
    bench: Option<Bench>,
    /// Started by the button: scrolls by itself and doesn't quit.
    button_test: bool,
    result: SharedString,
    opened: Instant,
    drawn: bool,
    _input_events: Subscription,
}

impl Chat {
    fn new(opened: Instant, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let count = std::env::var("VOICAW_MESSAGES")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(10_000);
        let messages = messages::sample(count);
        let list = ListState::new(messages.len(), ListAlignment::Bottom, px(400.));
        list.set_follow_mode(FollowMode::Tail);
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Message Test friend")
                .submit_on_enter(true)
        });
        let events = cx.subscribe_in(&input, window, |this, input, event, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = event {
                let text = input.read(cx).value().trim().to_string();
                if text.is_empty() {
                    return;
                }
                let at = this.messages.len();
                this.messages.push(Message::mine(at, text));
                this.list.splice(at..at, 1);
                this.list.scroll_to_end();
                input.update(cx, |input, cx| input.set_value("", window, cx));
                cx.notify();
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        Self {
            messages,
            list,
            input,
            bench: None,
            button_test: false,
            result: "".into(),
            opened,
            drawn: false,
            _input_events: events,
        }
    }

    /// Redraws on every frame for ten seconds while xinput.py turns the wheel, then reports.
    fn bench_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        let bench = self.bench.get_or_insert_with(|| {
            println!("memory at rest: {} MB", memory_mb());
            Bench {
                started: now,
                last: now,
                frames: Vec::new(),
            }
        });
        bench.frames.push(now - bench.last);
        bench.last = now;
        if now - bench.started > Duration::from_secs(10) {
            let mut frames = bench.frames.split_off(1);
            frames.sort();
            let ms = |d: Duration| d.as_secs_f64() * 1000.;
            println!(
                "scrolling: {} frames in 10 s, median {:.1} ms, 99th {:.1} ms, worst {:.1} ms",
                frames.len(),
                ms(frames[frames.len() / 2]),
                ms(frames[frames.len() * 99 / 100]),
                ms(*frames.last().unwrap()),
            );
            println!("memory after scrolling: {} MB", memory_mb());
            println!(
                "top message now: {} of {}",
                self.list.logical_scroll_top().item_ix,
                self.messages.len()
            );
            if self.button_test {
                self.result = format!(
                    "{} frames in 10 s, median {:.1} ms, slowest 1% {:.1} ms, worst {:.1} ms",
                    frames.len(),
                    ms(frames[frames.len() / 2]),
                    ms(frames[frames.len() * 99 / 100]),
                    ms(*frames.last().unwrap()),
                )
                .into();
                cx.write_to_clipboard(ClipboardItem::new_string(self.result.to_string()));
                self.bench = None;
                self.button_test = false;
                cx.notify();
            } else {
                cx.quit();
            }
            return;
        }
        if self.button_test {
            self.list.scroll_by(px(-40.));
        }
        cx.notify();
        cx.on_next_frame(window, |this, window, cx| this.bench_frame(window, cx));
    }

    fn row(&self, ix: usize) -> gpui::AnyElement {
        let m = &self.messages[ix];
        div()
            .w_full()
            .flex()
            .gap_3()
            .px_4()
            .py_2()
            .child(
                div()
                    .size_10()
                    .flex_none()
                    .rounded_full()
                    .bg(rgb(m.colour))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(SharedString::from(m.author[..1].to_string())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(div().text_color(rgb(m.colour)).child(m.author))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0x949ba4))
                                    .child(m.time.clone()),
                            ),
                    )
                    .child(TextView::markdown(("message", ix), m.text.clone()).selectable(true))
                    .when_some(m.picture.clone(), |el, path| {
                        el.child(img(path).w(px(320.)).h(px(200.)).rounded_md().mt_1())
                    }),
            )
            .into_any_element()
    }
}

impl Render for Chat {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.drawn {
            self.drawn = true;
            let opened = self.opened;
            cx.on_next_frame(window, move |_, window, cx| {
                println!("first frame after {} ms", opened.elapsed().as_millis());
                if std::env::var_os("VOICAW_BENCH").is_some() {
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(3)).await;
                        this.update_in(cx, |this, window, cx| this.bench_frame(window, cx))
                            .ok();
                    })
                    .detach();
                }
            });
        }
        let this = cx.entity();
        div()
            .size_full()
            .flex()
            .bg(rgb(0x313338))
            .text_color(rgb(0xdbdee1))
            .child(
                div()
                    .w(px(260.))
                    .flex_none()
                    .bg(rgb(0x2b2d31))
                    .p_2()
                    .children(
                        ["Test friend", "Another friend", "Group of three", "Notes"].map(|name| {
                            div()
                                .id(name)
                                .px_3()
                                .py_2()
                                .rounded_md()
                                .hover(|s| s.bg(rgb(0x404249)))
                                .child(name)
                        }),
                    )
                    .child(
                        div()
                            .id("scroll-test")
                            .mt_4()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(rgb(0x5865f2))
                            .child("Scroll test (10 s)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.bench.is_some() {
                                    return;
                                }
                                // Away from the very end, where scroll_by snaps back.
                                this.list.scroll_to(gpui::ListOffset {
                                    item_ix: this.messages.len().saturating_sub(40),
                                    offset_in_item: px(0.),
                                });
                                this.button_test = true;
                                this.result = "scrolling...".into();
                                this.bench_frame(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .id("result")
                            .p_3()
                            .text_sm()
                            .cursor_pointer()
                            .child(self.result.clone())
                            .when(!self.result.is_empty() && self.bench.is_none(), |el| {
                                el.child(
                                    div()
                                        .text_color(rgb(0x949ba4))
                                        .child("Copied. Click to copy again."),
                                )
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.bench.is_none() {
                                    let text = this.result.to_string();
                                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        list(self.list.clone(), move |ix, _, cx| this.read(cx).row(ix))
                            .flex_1()
                            .min_h_0(),
                    )
                    .child(div().p_4().child(Textarea::new(&self.input).h(px(72.)))),
            )
    }
}

/// This process's own memory (PSS, as e2e/desktopmemory.mjs measures Electron's). Linux only.
fn memory_mb() -> u64 {
    std::fs::read_to_string("/proc/self/smaps_rollup")
        .ok()
        .and_then(|s| {
            let line = s.lines().find(|l| l.starts_with("Pss:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .unwrap_or(0)
        / 1024
}

fn main() {
    let opened = Instant::now();
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                let chat = cx.new(|cx| Chat::new(opened, window, cx));
                cx.new(|cx| Root::new(chat, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
    });
}

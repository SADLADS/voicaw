//! How fast a video is decoded: `speed FILE WIDTH [card]`. Built with `--release`, beside the decoder.

use std::path::Path;
use std::time::{Duration, Instant};

use voicaw_video::{Piece, Size, Video};

#[allow(clippy::print_stdout)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let file = std::fs::File::open(arguments.next().ok_or("which file?")?)?;
    let width: u32 = arguments.next().ok_or("how wide?")?.parse()?;
    let decoder = std::env::current_exe()?;
    let decoder =
        decoder.parent().and_then(Path::parent).ok_or("no folder")?.join("voicaw-decoder");
    let began = Instant::now();
    let mut video = Video::open(&decoder, file, arguments.next().is_some())?;
    println!("opened after {:?}: {:?}", began.elapsed(), video.about());
    video.fit(Size { width, height: width })?;
    let (mut pictures, mut slowest) = (0, Duration::ZERO);
    let mut last = Instant::now();
    loop {
        match video.piece()? {
            Piece::Picture { .. } => {
                if pictures == 0 {
                    println!("first picture after {:?}", began.elapsed());
                } else {
                    slowest = slowest.max(last.elapsed());
                }
                pictures += 1;
                last = Instant::now();
            }
            Piece::Sound { .. } => {}
            Piece::End => break,
        }
    }
    println!(
        "{pictures} pictures, {:.0} a second",
        f64::from(pictures) / began.elapsed().as_secs_f64()
    );
    println!("slowest {slowest:?}");
    let sought = Instant::now();
    video.seek(Duration::from_secs(3))?;
    while !matches!(video.piece()?, Piece::Picture { .. } | Piece::End) {}
    println!("went to 3 s in {:?}", sought.elapsed());
    #[cfg(target_os = "linux")]
    {
        let read = |what| std::fs::read_to_string(format!("/proc/{}/{what}", video.process()));
        let status = read("status")?;
        let memory =
            status.lines().filter(|line| line.starts_with("VmHWM") || line.starts_with("VmPeak"));
        println!("{}", memory.collect::<Vec<_>>().join(", "));
        let stat = read("stat")?;
        let times: Vec<_> = stat.split(' ').skip(13).take(2).collect();
        println!("processor time (hundredths of a second): {}", times.join(" + "));
    }
    Ok(())
}

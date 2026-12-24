//! The two processes together, on the PDFs of `vectors/pdf.mjs`.

use std::path::Path;
use std::{fs, thread, time};

use voicaw_pdf::{Document, Error, Findable, Part, Size, Target, Wanted};

fn open(pdf: &[u8], password: &str) -> Result<Document, Error> {
    Document::open_with(Path::new(env!("CARGO_BIN_EXE_voicaw-pdf")), pdf, password)
}

fn read(name: &str) -> Vec<u8> {
    let path = format!("{}/../vectors/data/{name}.pdf", env!("CARGO_MANIFEST_DIR"));
    fs::read(path).expect("run node native/vectors/pdf.mjs")
}

fn whole(page: usize, scale: f32) -> Part {
    Part {
        page,
        scale,
        left: 0,
        top: 0,
        width: (595. * scale) as u16,
        height: (842. * scale) as u16,
    }
}

fn dark(pixels: &[u8]) -> usize {
    pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[0] < 128).count()
}

#[test]
fn draws_pages() {
    let mut pdf = open(&read("pages"), "").unwrap();
    assert_eq!(pdf.pages(), [Size { width: 595., height: 842. }; 12]);
    let one = pdf.draw(whole(0, 1.)).unwrap();
    assert_eq!(one.len(), 595 * 842 * 4);
    assert!(one.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    assert!((100..10_000).contains(&dark(&one)), "{} dark ones", dark(&one));
    assert_ne!(one, pdf.draw(whole(11, 1.)).unwrap(), "it says Page 12");
    assert_eq!(one, pdf.draw(whole(0, 1.)).unwrap());
    // More than it remembers.
    for _ in 0..70 {
        pdf.draw(whole(1, 0.1)).unwrap();
    }
}

#[test]
fn a_part_is_the_same_as_in_the_whole() {
    let mut pdf = open(&read("pages"), "").unwrap();
    let whole = whole(0, 2.);
    let all = pdf.draw(whole).unwrap();
    let part = Part { left: 100, top: 80, width: 300, height: 200, ..whole };
    let pixels = pdf.draw(part).unwrap();
    assert!(dark(&pixels) > 100);
    let row = |y: usize| &all[((80 + y) * usize::from(whole.width) + 100) * 4..][..300 * 4];
    let differs = (0..200)
        .flat_map(|y| row(y).iter().zip(&pixels[y * 300 * 4..]))
        .map(|(a, b)| a.abs_diff(*b))
        .max();
    assert!(differs <= Some(2), "{differs:?}");
}

#[test]
fn asks_for_the_password() {
    let locked = read("locked");
    assert!(matches!(open(&locked, ""), Err(Error::Password)));
    assert!(matches!(open(&locked, "wrong"), Err(Error::Password)));
    let mut pdf = open(&locked, "secret").unwrap();
    assert!(dark(&pdf.draw(whole(0, 1.)).unwrap()) > 50);
}

#[test]
fn refuses_what_is_no_pdf() {
    for bytes in [&b""[..], b"hello", b"%PDF-1.7\n%%EOF", &read("pages")[..300]] {
        assert!(matches!(open(bytes, ""), Err(Error::Unreadable)));
    }
}

#[test]
fn draws_a_hostile_one_like_any_other() {
    let mut pdf = open(&read("hostile"), "").unwrap();
    assert!(dark(&pdf.draw(whole(0, 1.)).unwrap()) > 100);
}

#[test]
fn a_process_that_dies_is_an_error() {
    let mut pdf = open(&read("pages"), "").unwrap();
    // No such page: only a bug here could ask, and it ends the process.
    assert!(matches!(pdf.draw(whole(12, 1.)), Err(Error::Stopped(_))));
    assert!(matches!(pdf.draw(whole(0, 1.)), Err(Error::Stopped(_))));
}

#[test]
#[cfg(target_os = "linux")]
fn has_little_memory_and_ends_when_closed() {
    let pdf = open(&read("pages"), "").unwrap();
    let process = format!("/proc/{}", pdf.process());
    let limits = fs::read_to_string(format!("{process}/limits")).unwrap();
    let memory = limits.lines().find(|line| line.starts_with("Max address space")).unwrap();
    assert!(memory.contains(" 2147483648 "), "{memory}");
    drop(pdf);
    assert!(!fs::exists(&process).unwrap());
}

/// Drawing it would take years.
#[test]
fn an_endless_one_is_stopped() {
    let mut pdf = open(&read("endless"), "").unwrap();
    let started = time::Instant::now();
    let drawing = thread::spawn(move || pdf.draw(whole(0, 1.)).map(|_| ()));
    assert!(matches!(drawing.join().unwrap(), Err(Error::Stopped(_))));
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn reads_text_and_contents() {
    let mut pdf = open(&read("pages"), "").unwrap();
    let (text, links) = pdf.read(1).unwrap();
    let lines: Vec<_> = text.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(lines, ["Page 2", "The quick brown fox jumps over the lazy dog."]);
    assert_eq!(links, []);
    // 28 high at 72, 770 from the bottom.
    let [(left, top), _, (right, bottom), _] = text.lines[0].quad(0..6).unwrap();
    assert!((left - 72.).abs() < 0.1 && (150. ..170.).contains(&right), "{left} to {right}");
    assert!((top - 48.2).abs() < 0.1 && (bottom - 79.).abs() < 0.1, "{top} to {bottom}");
    let fox = Findable::new(&text).find(&Wanted::new("FOX").unwrap());
    assert_eq!(fox.len(), 1);
    assert_eq!(text.copy(fox[0].clone()), "fox");

    let contents = pdf.contents().unwrap();
    assert_eq!(contents.len(), 12);
    assert_eq!(contents[2].title, "Chapter 3");
    assert_eq!(contents[2].target, Some(Target::Page { page: 2, top: Some(0.) }));
}

/// As `client/src/services/pdf/testPdfs.js` says: only what opens a web address is a link.
#[test]
fn a_hostile_ones_links_are_only_addresses() {
    let mut pdf = open(&read("hostile"), "").unwrap();
    let (_, links) = pdf.read(0).unwrap();
    let web = |address: &str| Target::Web(address.into());
    let targets: Vec<_> = links.into_iter().map(|link| link.target).collect();
    assert_eq!(
        targets,
        [
            web("https://evil.test/js"),
            web("https://evil.test/remote.pdf"),
            web("https://example.com/fine")
        ]
    );
    assert_eq!(pdf.contents().unwrap(), []);
}

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

use futures::executor::block_on;

use super::*;
use crate::attachment::Opener;
use crate::server::Place as ServerPlace;

const PART: u64 = 32 * (PIECE + TAG);

/// The server and its store in one, as far as uploads go.
#[derive(Default)]
struct Fake {
    address: String,
    /// What was put where.
    puts: HashMap<String, Vec<u8>>,
    /// All that was asked, but for what was put.
    asked: Vec<String>,
    /// How often putting it there still fails.
    fails: HashMap<String, u32>,
    part_size: u64,
}

type Shared = Arc<Mutex<Fake>>;

impl Fake {
    fn answer(&mut self, method: &str, path: &str, body: Vec<u8>) -> (u16, String) {
        let there = &self.address;
        if method == "PUT" {
            if let Some(left) = self.fails.get_mut(path).filter(|left| **left > 0) {
                *left -= 1;
                return (500, String::new());
            }
            self.puts.insert(path.to_owned(), body);
            return (200, String::new());
        }
        self.asked.push(format!("{method} {path}"));
        let answer = if path.starts_with("/api/upload_file?") {
            let name = format!("{}.bin", self.asked.len());
            json!({ "uploadUrl": format!("{there}/{name}"), "fileUrl": format!("{there}/uploads/{name}") })
        } else if path == "/api/upload_file/multipart" {
            let asked: serde_json::Value = serde_json::from_slice(&body).unwrap();
            let count = asked["size"].as_u64().unwrap().div_ceil(PART);
            json!({ "name": "big.bin", "fileUrl": format!("{there}/uploads/big.bin"), "partSize": self.part_size, "partCount": count })
        } else if let Some((_, part)) = path.split_once("/parts/") {
            json!({ "url": format!("{there}/part/{part}") })
        } else {
            json!({})
        };
        (200, answer.to_string())
    }
}

fn serve(stream: TcpStream, fake: &Shared) -> io::Result<()> {
    let mut from = BufReader::new(stream);
    let mut line = String::new();
    from.read_line(&mut line)?;
    let mut words = line.split(' ').map(str::to_owned);
    let (method, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let mut length = 0;
    loop {
        let mut line = String::new();
        from.read_line(&mut line)?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(says) = line.to_lowercase().strip_prefix("content-length:") {
            length = says.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    let (status, answer) = fake.lock().unwrap().answer(&method, &path, body);
    let length = answer.len();
    let head =
        format!("HTTP/1.1 {status} It\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
    from.get_mut().write_all((head + &answer).as_bytes())
}

fn fake() -> (Server, Shared) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let place = ServerPlace::new(&format!("{address}/api/"), "ws://127.0.0.1:9/").unwrap();
    let fake = Shared::new(Mutex::new(Fake { address, part_size: PART, ..Fake::default() }));
    let shared = fake.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let fake = shared.clone();
            std::thread::spawn(move || serve(stream.unwrap(), &fake));
        }
    });
    (Server::new(place, None).unwrap(), fake)
}

fn plain(size: u64) -> Vec<u8> {
    (0..size).map(|at| (at * 31 + (at >> 8)) as u8).collect()
}

fn outgoing(source: Source) -> Outgoing {
    let (kind, small) = ("image/png".into(), None);
    Outgoing {
        source,
        kind,
        shape: None,
        length: None,
        pages: None,
        voice: None,
        is_spoiler: false,
        small,
    }
}

fn opened(address: &Address, stored: &[u8]) -> Vec<u8> {
    let opener =
        Opener::new(&address.key, address.nonce.as_ref().unwrap(), address.size.unwrap()).unwrap();
    assert_eq!(stored.len() as u64, opener.stored_size());
    let pieces = stored.chunks((PIECE + TAG) as usize).enumerate();
    pieces
        .flat_map(|(piece, stored)| {
            let mut stored = stored.to_vec();
            opener.open(piece as u64, &mut stored).unwrap();
            stored
        })
        .collect()
}

#[test]
fn a_picture_goes_as_it_is() {
    let (_, fake) = fake();
    let url = format!("{}/src/5", fake.lock().unwrap().address);
    block_on(put_picture(url.clone(), plain(1000), "image/webp")).unwrap();
    assert_eq!(fake.lock().unwrap().puts["/src/5"], plain(1000));
    fake.lock().unwrap().fails.insert("/src/5".into(), 1);
    let refused = block_on(put_picture(url, plain(10), "image/webp"));
    assert_eq!(refused, Err(NotSent::Store(Some(500))));
}

#[test]
fn a_small_one_goes_in_one_request_after_its_picture() {
    let (server, fake) = fake();
    for size in [0, 1000, PIECE + 5] {
        {
            let mut fake = fake.lock().unwrap();
            fake.asked.clear();
            fake.puts.clear();
        }
        let mut file = outgoing(Source::memory(plain(size)));
        (file.shape, file.small) = (Some((10, 20)), Some(b"small"[..].into()));
        let stored = file.stored_size();
        let (told, hears) = watch::channel(0);
        let address = Address::read(&block_on(file.send(&server, told)).unwrap()).unwrap();
        assert_eq!((address.shape, address.size), (Some((10, 20)), Some(size)));
        assert_eq!(*hears.borrow(), stored);
        let fake = fake.lock().unwrap();
        assert_eq!(fake.asked[1], format!("GET /api/upload_file?type={KIND}&size={stored}"));
        assert_eq!(address.poster, Some(format!("{}/uploads/1.bin", fake.address)));
        assert_eq!(opened(&address, &fake.puts["/2.bin"]), plain(size));
        let small = super::super::Whole::Poster.open(&address.key, fake.puts["/1.bin"].clone());
        assert_eq!(small.unwrap(), b"small");
    }
}

#[test]
fn the_same_file_is_never_encrypted_the_same_way() {
    let (server, fake) = fake();
    let file = outgoing(Source::memory(plain(1000)));
    let send = || block_on(file.clone().send(&server, watch::channel(0).0)).unwrap();
    let [one, other] = [send(), send()].map(|address| Address::read(&address).unwrap());
    assert!(one.key != other.key && one.nonce != other.nonce);
    // The box counts on it, to know how long a message is going to be.
    assert_eq!((one.key.len(), other.key.len()), (43, 43));
    let fake = fake.lock().unwrap();
    assert_ne!(fake.puts["/1.bin"], fake.puts["/2.bin"]);
}

#[test]
fn a_big_one_goes_in_parts_and_one_that_fails_goes_again() {
    let (server, fake) = fake();
    fake.lock().unwrap().fails.insert("/part/2".into(), 1);
    let folder = std::env::temp_dir().join(format!("voicaw-upload-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("big");
    let file = plain(2 * 32 * PIECE + 5000);
    fs::write(&path, &file).unwrap();
    let big = outgoing(Source::file(path.clone()).unwrap());
    let (told, hears) = watch::channel(0);
    let stored = big.stored_size();
    let address = Address::read(&block_on(big.clone().send(&server, told)).unwrap()).unwrap();
    assert_eq!(*hears.borrow(), stored);
    {
        let fake = fake.lock().unwrap();
        let parts = [1, 2, 3].map(|part| fake.puts[&format!("/part/{part}")].clone());
        assert_eq!(parts.each_ref().map(|part| part.len() as u64), [PART, PART, stored - 2 * PART]);
        assert!(opened(&address, &parts.concat()) == file);
        assert_eq!(fake.asked.last().unwrap(), "POST /api/upload_file/multipart/big.bin/complete");
        assert_eq!(fake.asked.len(), 6, "{:?}", fake.asked);
    }
    // It's another file by now.
    fs::write(&path, plain(5)).unwrap();
    assert_eq!(block_on(big.send(&server, watch::channel(0).0)), Err(NotSent::File));
    assert!(Source::file(folder.clone()).is_err());
    fs::remove_dir_all(&folder).unwrap();
}

/// Until the server's told to forget the big one.
fn is_forgotten(fake: &Shared) {
    let forget = "DELETE /api/upload_file/multipart/big.bin";
    for _ in 0..250 {
        if fake.lock().unwrap().asked.iter().any(|asked| asked == forget) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("it's still there");
}

#[test]
fn what_doesn_t_arrive_is_forgotten() {
    let big = outgoing(Source::memory(plain(MOST_AT_ONCE)));
    let (server, fakes) = fake();
    fakes.lock().unwrap().fails.insert("/part/1".into(), 9);
    let sent = block_on(big.clone().send(&server, watch::channel(0).0));
    assert_eq!(sent, Err(NotSent::Store(Some(500))));
    assert_eq!(fakes.lock().unwrap().fails["/part/1"], 6);
    is_forgotten(&fakes);

    // Parts that pieces don't fit in.
    let (server, fakes) = fake();
    fakes.lock().unwrap().part_size = PART + 1;
    let sent = block_on(big.clone().send(&server, watch::channel(0).0));
    assert_eq!(sent, Err(NotSent::Server(Failure::odd())));
    is_forgotten(&fakes);

    // Nobody waits any more.
    let (server, fakes) = fake();
    fakes.lock().unwrap().fails.insert("/part/1".into(), 9);
    let (told, mut hears) = watch::channel(0);
    let sending = big.send(&server, told);
    network().block_on(async {
        tokio::select! {
            _ = sending => panic!("it can't"),
            _ = hears.changed() => {}
        }
    });
    is_forgotten(&fakes);
}

#[test]
fn one_that_stands_still_is_given_up() {
    let count = Count::new(2, None);
    let long = Duration::from_millis(200);
    network().block_on(async {
        let moves = async {
            for sent in 1..=8 {
                count.set(0, sent);
                sleep(long / 4).await;
            }
        };
        let began = std::time::Instant::now();
        tokio::join!(moves, count.stands_still(0, long));
        assert!(began.elapsed() >= long * 2);
    });
}

#[test]
fn the_largest_file_still_fits_once_encrypted() {
    let limit = 500 * 1024 * 1024;
    let largest = largest_file(limit);
    let stored = |size: u64| size + size.div_ceil(PIECE) * TAG;
    assert!(stored(largest) <= limit && stored(largest + PIECE) > limit);
}

/// A real server, and today's app as who opens it.
#[cfg(target_os = "linux")]
#[test]
fn todays_app_opens_what_was_sent() {
    use data_encoding::BASE64;
    use sha2::{Digest, Sha256};

    use crate::throwaway::Throwaway;

    let throwaway = Throwaway::start();
    throwaway.register("ann", "ann's password");
    let (server, _) = throwaway.log_in("ann", "ann's password").unwrap();
    let mut today = throwaway.todays_app("ann", "ann's password");
    for size in [0, 1000, 17 * 1024 * 1024] {
        let file = plain(size);
        let hash = BASE64.encode(&Sha256::digest(&file));
        let mut file = outgoing(Source::memory(file));
        (file.shape, file.small) = (Some((640, 360)), Some(b"small"[..].into()));
        let address = block_on(file.send(&server, watch::channel(0).0)).unwrap();
        let expected = json!({
            "type": "image/png", "size": size, "width": 640, "height": 360,
            "sha256": hash, "poster": BASE64.encode(b"small"),
        });
        assert_eq!(today.does(json!(["file", address])), expected);
    }
}

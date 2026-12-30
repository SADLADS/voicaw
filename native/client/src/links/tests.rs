use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::{env, fs, process, thread};

use futures::executor::block_on;
use voicaw_core::link_cleaner::clean_link;

use super::*;
use crate::server::Place;

fn cleaned(rules: &Rules<Theirs>, link: &str) -> String {
    clean_link(link, rules).into_owned()
}

#[test]
#[cfg(target_os = "linux")]
fn our_own_are_todays() {
    let script = "import('./client/src/utils/linkRulesBuiltIn.js').then((it) => console.log(JSON.stringify([...it.BUILT_IN_RULES, ...it.KEEP_RULES])))";
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let node = process::Command::new("node").args(["-e", script]).current_dir(root).output();
    let todays: Vec<Value> = serde_json::from_slice(&node.unwrap().stdout).unwrap();
    assert_eq!(built_in(), todays);
}

// linkCleaner.test.js's, but for what link_cleaner.rs tests itself.
#[test]
fn takes_out_tracking_and_keeps_what_the_link_needs() {
    let rules = compiled(built_in().iter());
    for (link, clean) in [
        ("https://x.com/News/status/21?a=lnRAVV&s=20", "https://x.com/News/status/21"),
        ("https://youtu.be/abc?si=XYZ&t=90", "https://youtu.be/abc?t=90"),
        (
            "https://www.youtube.com/watch?v=abc&list=PL1&index=3&pp=ygU&t=1m2s",
            "https://www.youtube.com/watch?v=abc&list=PL1&index=3&t=1m2s",
        ),
        ("https://a.test/a?id=5&utm_source=n&fbclid=1#part", "https://a.test/a?id=5#part"),
        ("https://example.com/?s=20&t=5", "https://example.com/?s=20&t=5"),
    ] {
        assert_eq!(cleaned(&rules, link), clean);
    }
}

#[test]
fn the_lists_regexes_are_javascripts_and_hosts_a_browsers() {
    let rules = [
        json!({ "p": "/^ref(?!_keep)/i" }),
        json!({ "p": "x", "h": ["xn--bcher-kva.test"] }),
        json!({ "p": "*", "u": "\\/out\\?" }),
        // These make no sense.
        json!({ "p": "/(/" }),
        json!({ "p": 5 }),
        json!(null),
        json!({ "p": "a", "u": "(" }),
    ];
    let rules = compiled(rules.iter());
    assert_eq!((rules.remove.len(), rules.keep.len()), (3, 0));
    for (link, clean) in [
        ("https://a.test/?REF_id=1&ref_keep=2", "https://a.test/?ref_keep=2"),
        ("https://BÜCHER.test/?x=1&y=2", "https://BÜCHER.test/?y=2"),
        ("https://a.test/?%72ef=1&ok=%E0%A4%A", "https://a.test/?ok=%E0%A4%A"),
        ("https://a.test/OUT?u=1&v=2#x", "https://a.test/OUT#x"),
    ] {
        assert_eq!(cleaned(&rules, link), clean);
    }
}

/// Gives these answers, one after another, and says what was asked for. After that there's none.
fn server(answers: Vec<Value>) -> (Server, Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, asked) = channel();
    thread::spawn(move || {
        for answer in answers {
            let (mut client, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(client.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            lines.map_while(Result::ok).take_while(|line| !line.is_empty()).for_each(drop);
            tell.send(first.split(' ').nth(1).unwrap().to_owned()).unwrap();
            let body = answer.to_string();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close";
            write!(client, "{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let api = format!("http://127.0.0.1:{port}/api/");
    let place = Place::new(&api, &format!("ws://127.0.0.1:{port}/")).unwrap();
    (Server::new(place, None).unwrap(), asked)
}

// linkRules.test.js's.
#[test]
fn the_servers_list_is_added_kept_and_dropped() {
    const LINK: &str = "https://shop.test/x?ref=1&utm_source=a";
    const OURS: &str = "https://shop.test/x?ref=1";
    const BOTH: &str = "https://shop.test/x";
    let folder = env::temp_dir().join(format!("voicaw-links-{}", process::id()));
    let list = json!({ "v": 1, "rules": [{ "p": "ref", "h": ["shop.test"] }] });
    let (server, asked) = server(vec![
        json!({ "enabled": true, "list": null }),
        json!({ "enabled": true, "etag": "\"e 1\"", "list": list }),
        json!({ "enabled": true, "etag": "\"e 1\"", "unchanged": true }),
        json!({ "enabled": false }),
    ]);
    let next = || asked.try_recv().ok();
    let rules = LinkRules::new(&folder);
    let ask = |rules: &LinkRules, now| block_on(rules.refresh(&server, now));
    let start = STAYS * 100;

    ask(&rules, start);
    assert_eq!((next().as_deref(), &*rules.clean(LINK)), (Some("/api/link-rules"), OURS));
    // It didn't have it yet: asked again at once.
    ask(&rules, start + 1);
    assert_eq!((next().as_deref(), &*rules.clean(LINK)), (Some("/api/link-rules"), BOTH));
    ask(&rules, start + STAYS);
    assert_eq!(next(), None);

    // Started again, it's still there.
    let rules = LinkRules::new(&folder);
    assert_eq!(rules.clean(LINK), BOTH);
    ask(&rules, start + 1 + STAYS);
    assert_eq!(next().as_deref(), Some("/api/link-rules?have=%22e+1%22"));
    assert_eq!(rules.clean(LINK), BOTH);
    ask(&rules, start + STAYS * 2);
    assert_eq!(next(), None);

    // An admin turned it off.
    ask(&rules, start + STAYS * 3);
    assert_eq!((next().is_some(), &*rules.clean(LINK)), (true, OURS));
    assert_eq!(LinkRules::new(&folder).clean(LINK), OURS);
    // And now it doesn't answer.
    ask(&rules, start + STAYS * 5);
    assert_eq!(rules.clean(LINK), OURS);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn another_servers_list_is_asked_for_anew() {
    let folder = env::temp_dir().join(format!("voicaw-links-other-{}", process::id()));
    let answer =
        |name: &str| json!({ "enabled": true, "etag": name, "list": { "rules": [{ "p": name }] } });
    let (one, _asked_one) = server(vec![answer("one")]);
    let (two, asked) = server(vec![answer("two")]);
    let rules = LinkRules::new(&folder);
    block_on(rules.refresh(&one, STAYS * 2));
    assert_eq!(rules.clean("https://a.test/?one=1&two=2"), "https://a.test/?two=2");
    block_on(rules.refresh(&two, STAYS * 2 + 1));
    assert_eq!(asked.recv().unwrap(), "/api/link-rules");
    assert_eq!(rules.clean("https://a.test/?one=1&two=2"), "https://a.test/?one=1");
    fs::remove_dir_all(&folder).unwrap();
}

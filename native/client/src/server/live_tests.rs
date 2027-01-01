use serde_json::json;
use tokio::net::TcpListener;
use tokio_tungstenite::accept_async;

use super::*;
use crate::account::change_password;
use crate::server::{Place, Reach, wait_for};
use crate::throwaway::Throwaway;

const PASSWORD: &str = "correct horse";

/// The next one of these, whatever comes before it.
fn next(news: &mut UnboundedReceiver<News>, wanted: &str) -> Value {
    wait_for(async {
        loop {
            match timeout(Duration::from_secs(10), news.recv()).await {
                Ok(Some(News::Event { kind, body })) if kind == wanted => return body,
                Ok(Some(News::Event { .. })) => {}
                other => panic!("{other:?} instead of {wanted}"),
            }
        }
    })
}

fn ended(news: &mut UnboundedReceiver<News>) -> Ended {
    wait_for(async {
        loop {
            match timeout(Duration::from_secs(10), news.recv()).await {
                Ok(Some(News::LoggedOut(ended))) => return ended,
                Ok(Some(News::Event { .. })) => {}
                other => panic!("{other:?} instead of the end"),
            }
        }
    })
}

fn reaches(server: &Server, what: &str, is_so: impl FnMut(&Reach) -> bool) {
    let mut reach = server.reach();
    let there =
        wait_for(async { timeout(Duration::from_secs(10), reach.wait_for(is_so)).await.is_ok() });
    assert!(there, "never {what}: {:?}", server.reach().borrow());
}

fn is_waiting(reach: &Reach) -> bool {
    matches!(reach.socket, Socket::Waiting { .. })
}

#[test]
fn hears_what_happens_until_the_login_ends() {
    let throwaway = Throwaway::start();
    for username in ["ann", "ben"] {
        let user =
            json!({ "username": username, "password": PASSWORD, "terms": throwaway.terms() });
        throwaway.today("register", user);
    }
    let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    let (ben, his) = throwaway.log_in("ben", PASSWORD).unwrap();
    let (live, mut news) = Live::start(&ann, Presence::default());
    next(&mut news, "presence_snapshot");
    reaches(&ann, "online", |reach| reach.socket == Socket::Online && !reach.is_trouble());

    let (away, mut heard) = Live::start(&ben, Presence::default());
    next(&mut heard, "presence_snapshot");
    let status = next(&mut news, "user_status");
    assert_eq!((person_in(&status), &status["status"]), (Some(his.account.id), &json!("online")));
    live.set_presence(Presence { chat: Some("dm".into()), ..Presence::default() });
    live.input();
    live.check();
    drop(away);
    reaches(&ben, "off", |reach| reach.socket == Socket::Off);

    // Another device of hers changes the password.
    let (other, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    wait_for(change_password(&other, "ann", PASSWORD, "another password")).unwrap();
    assert_eq!(ended(&mut news), Ended::LoggedOut);
    reaches(&ann, "off", |reach| *reach == Reach::default());
}

#[test]
fn says_for_how_long_the_computer_was_not_used() {
    let used = Used::new();
    let ago = |ms| now() - ms;
    used.here.store(ago(60_000), Ordering::Relaxed);
    assert!((60_000..61_000).contains(&used.away()));
    // In another window since, or longer ago than here.
    used.anywhere.store(ago(5_000), Ordering::Relaxed);
    assert!((5_000..6_000).contains(&used.away()));
    used.anywhere.store(ago(90_000), Ordering::Relaxed);
    assert!((60_000..61_000).contains(&used.away()));
    used.is_locked.store(true, Ordering::Relaxed);
    assert_eq!(used.away(), LOCKED);
}

#[test]
fn comes_back_by_itself() {
    let mut throwaway = Throwaway::start();
    let user = json!({ "username": "ann", "password": PASSWORD, "terms": throwaway.terms() });
    throwaway.today("register", user);
    let (ann, _) = throwaway.log_in("ann", PASSWORD).unwrap();
    let (live, mut news) = Live::start(&ann, Presence::default());
    next(&mut news, "presence_snapshot");
    throwaway.stop();
    reaches(&ann, "waiting", |reach| is_waiting(reach) && reach.is_trouble());
    throwaway.start_again();
    live.try_now();
    // It's a new server, which has forgotten her.
    assert_eq!(ended(&mut news), Ended::LoggedOut);
}

#[test]
fn a_connection_that_only_looks_open_is_given_up() {
    let (silent, taken) = wait_for(async {
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = silent.local_addr().unwrap();
        (address, silent)
    });
    network().spawn(async move {
        let mut open = Vec::new();
        while let Ok((stream, _)) = taken.accept().await {
            open.push(accept_async(stream).await);
        }
    });
    let place = Place::new(&format!("http://{silent}/api/"), &format!("ws://{silent}/"));
    let login = Login::read(&format!(
        "x.{}.x",
        data_encoding::BASE64URL_NOPAD.encode(br#"{"id":1,"sid":"a"}"#)
    ));
    let server = Server::new(place.unwrap(), login).unwrap();
    let (live, _news) = Live::start(&server, Presence::default());
    reaches(&server, "online", |reach| reach.socket == Socket::Online);
    live.check();
    reaches(&server, "waiting", is_waiting);
    live.try_now();
    reaches(&server, "online again", |reach| reach.socket == Socket::Online);
    // Logged out here: it ends without a word.
    server.set_login(None);
    live.check();
    reaches(&server, "off", |reach| reach.socket == Socket::Off);
}

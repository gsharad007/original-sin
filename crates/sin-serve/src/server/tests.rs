use tempfile::TempDir;

use super::*;
use crate::tests::{code, library};

fn server() -> (TempDir, Server) {
    let folder = tempfile::tempdir().expect("temp");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let tell: Tell = Arc::new(|_| ());
    let given = (folder.path().to_path_buf(), tell);
    let server = Server::on(listener, code(), given).expect("open");
    server.show(Some(library()));
    (folder, server)
}

/// All that is answered to what is sent, until the connection closes.
fn talk(server: &Server, sent: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port)).expect("connected");
    stream.write_all(sent.as_bytes()).expect("sent");
    let mut told = Vec::new();
    stream.read_to_end(&mut told).expect("told");
    String::from_utf8_lossy(&told).into_owned()
}

#[test]
fn a_device_enters_and_asks_twice_on_one_connection() {
    let (_folder, server) = server();
    let entered = talk(
        &server,
        "GET /?code=abcdefgh HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n",
    );
    let pass = entered.split("pass=").nth(1).and_then(|rest| rest.split(';').next());
    let head = format!("HTTP/1.1\r\nhost: localhost\r\ncookie: pass={}\r\n", pass.expect("a pass"));
    let sent = format!(
        "GET /api/lists {head}\r\nPOST /api/send?name=a.jpg {head}content-length: 3\r\n\r\none\
            GET /api/photos {head}connection: close\r\n\r\n"
    );
    let told = talk(&server, &sent);
    assert_eq!(told.matches("HTTP/1.1 200 OK").count(), 3, "{told}");
    assert!(
        told.contains("\"albums\"") && told.contains("\"waiting\"") && told.contains("\"total\":2")
    );
}

#[test]
fn what_is_not_understood_ends_the_connection() {
    let (_folder, server) = server();
    assert_eq!(talk(&server, "hello\r\n\r\n"), "");
    let chunked =
        "POST /api/send HTTP/1.1\r\nhost: localhost\r\ntransfer-encoding: chunked\r\n\r\n";
    assert!(talk(&server, chunked).starts_with("HTTP/1.1 411"));
    let refused = "POST /api/send HTTP/1.1\r\nhost: localhost\r\ncontent-length: 3\r\n\r\noneGET / HTTP/1.1\r\nhost: localhost\r\nconnection: close\r\n\r\n";
    let told = talk(&server, refused);
    assert!(told.starts_with("HTTP/1.1 401") && told.contains("name=\"code\""), "{told}");
}

#[test]
fn nothing_listens_once_it_is_closed() {
    let (_folder, server) = server();
    let port = server.port;
    drop(server);
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
}

#[test]
fn a_device_still_connected_is_told_nothing_once_the_door_is_shut() {
    let (_folder, server) = server();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port)).expect("connected");
    let ask = b"GET / HTTP/1.1\r\nhost: localhost\r\n\r\n";
    stream.write_all(ask).expect("sent");
    let mut told = vec![0; 15];
    stream.read_exact(&mut told).expect("told");
    assert_eq!(told, b"HTTP/1.1 200 OK");
    drop(server);
    drop(stream.write_all(ask));
    let mut rest = Vec::new();
    drop(stream.read_to_end(&mut rest));
    let more = String::from_utf8_lossy(&rest).matches("HTTP/1.1").count();
    assert_eq!(more, 0, "no second answer");
}

#[test]
fn only_so_many_connect_at_once() {
    let count = Arc::new(AtomicUsize::new(0));
    let guests: Vec<_> = (0..GUESTS).filter_map(|_| Guest::new(&count)).collect();
    assert!(guests.len() == GUESTS && Guest::new(&count).is_none());
    drop(guests);
    assert_eq!(count.load(Ordering::Acquire), 0);
    assert!(Guest::new(&count).is_some());
}

#[test]
fn the_address_and_the_link_name_this_computer() {
    let folder = tempfile::tempdir().expect("temp");
    let server = Server::open(code(), folder.path().into(), Arc::new(|_| ())).expect("open");
    let Some(address) = server.address() else { return };
    assert!(address.starts_with("http://") && address.ends_with(&format!(":{}", server.port)));
    assert_eq!(server.link(), Some(format!("{address}/?code=abcdefgh")));
}

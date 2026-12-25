//! A stand-in for a mail server, for the tests.

use crate::{account::Server, connection::Connection};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    thread::{self, JoinHandle},
};

/// Starts a server that accepts every command, and has no mail. Returns a connection to it, and the server's end of it,
/// with which the server can hang up.
pub fn start_accepting() -> (Connection, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its number").port();
    let connection = connect_to(port);
    let (mut stream, _) = listener.accept().expect("a connection");
    let server_end = stream.try_clone().expect("the same");
    thread::spawn(move || {
        let reader = BufReader::new(stream.try_clone().expect("the same"));
        let mut idle_tag = String::new();
        for line in reader.lines().map_while(Result::ok) {
            let answer = match line.split_once(' ') {
                Some((tag, "IDLE")) => {
                    idle_tag = tag.into();
                    "+ waiting\r\n".to_owned()
                }
                Some((tag, _)) => format!("{tag} OK\r\n"),
                None => format!("{idle_tag} OK\r\n"),
            };
            if stream.write_all(answer.as_bytes()).is_err() {
                return;
            }
        }
    });
    (connection, server_end)
}

fn connect_to(port: u16) -> Connection {
    let server_address =
        Server { host: "127.0.0.1".into(), port, user: String::new(), starts_with_tls: false };
    Connection::connect(&server_address, 1).expect("a connection")
}

/// Starts a server that is silent, except that it answers each line it gets with the next text in `answers`. Returns
/// a connection to it, and the thread that returns the lines when the connection has ended.
pub fn start(answers: &'static [&'static str]) -> (Connection, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its number").port();
    let server_thread = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a connection");
        let reader = BufReader::new(stream.try_clone().expect("the same"));
        let mut remaining_answers = answers.iter();
        reader
            .lines()
            .map_while(Result::ok)
            .inspect(|_| stream.write_all(remaining_answers.next().unwrap_or(&"").as_bytes()).expect("said"))
            .collect()
    });
    (connect_to(port), server_thread)
}

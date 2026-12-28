//! Small web servers for tests of what goes online (section 6.17, ADR 0054): no test asks a
//! real one.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use crate::signature::identity::SigningIdentity;
use crate::signature::timestamp;

/// Answers each request at `listener`, one after another and for as long as the program
/// runs, with what `answer` makes of its path and body: a status and a body.
pub fn serve(listener: &TcpListener, answer: impl Fn(&str, &[u8]) -> (u16, Vec<u8>)) {
    for stream in listener.incoming().flatten() {
        // (A client that hangs up has nothing to be told.)
        let _ = respond(stream, &answer);
    }
}

fn respond(
    stream: TcpStream,
    answer: &impl Fn(&str, &[u8]) -> (u16, Vec<u8>),
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or("/").to_owned();
    let mut len = 0;
    loop {
        line.clear();
        reader.read_line(&mut line)?;
        let header = line.trim().to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(n) = header.strip_prefix("content-length:") {
            len = n.trim().parse().unwrap_or(0);
        }
    }
    let mut body = Vec::new();
    Read::by_ref(&mut reader).take(len).read_to_end(&mut body)?;
    let (status, answer) = answer(&path, &body);
    // A redirect's body is where to.
    let head = if (300..400).contains(&status) {
        format!("Location: {}\r\n", String::from_utf8_lossy(&answer))
    } else {
        String::new()
    };
    let mut stream = reader.into_inner();
    write!(
        stream,
        "HTTP/1.1 {status} Answer\r\n{head}Content-Length: {}\r\nConnection: close\r\n\r\n",
        answer.len()
    )?;
    stream.write_all(&answer)?;
    stream.flush()
}

/// What the time server of `identity` answers to `query`, by the clock `at`.
pub fn time_server(identity: &SigningIdentity, query: &[u8], at: i64) -> (u16, Vec<u8>) {
    match timestamp::answer(query, identity, at) {
        Some(answer) => (200, answer),
        None => (400, Vec::new()),
    }
}

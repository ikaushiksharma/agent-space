//! A very small web server for the events agents send us. It listens on this Mac only.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

const MAX_HEAD: usize = 16 * 1024;
/// Events carry what a tool read or wrote, so they can be large.
const MAX_BODY: usize = 64 * 1024 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Post {
    pub token: String,
    pub body: Vec<u8>,
    stream: TcpStream,
}

/// Starts listening and returns the port. `handle` runs on a thread of its own for each event.
pub fn listen(handle: impl Fn(Post) + Clone + Send + 'static) -> io::Result<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let handle = handle.clone();
            thread::spawn(move || {
                if let Ok(post) = read(stream) {
                    handle(post);
                }
            });
        }
    });
    Ok(port)
}

impl Post {
    pub fn reply(&mut self, status: &str, body: &str) {
        let _ = respond(&mut self.stream, status, body);
    }

    /// A second handle that can reply later, while this one waits in `until_dropped`.
    pub fn later(&self) -> io::Result<impl FnOnce(String) + Send + use<>> {
        let mut stream = self.stream.try_clone()?;
        Ok(move |body: String| {
            let _ = respond(&mut stream, "200 OK", &body);
        })
    }

    /// Returns when the agent no longer waits for a reply.
    pub fn until_dropped(mut self) {
        let _ = self.stream.set_read_timeout(None);
        while matches!(self.stream.read(&mut [0; 64]), Ok(1..)) {}
    }
}

fn respond(stream: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
    let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
    let head = format!("HTTP/1.1 {status}\r\n{kind}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all((head + body).as_bytes())?;
    stream.shutdown(Shutdown::Write)
}

fn read(mut stream: TcpStream) -> io::Result<Post> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let mut data = Vec::new();
    let mut buffer = [0; 8 * 1024];
    let (start, length, token) = loop {
        let count = stream.read(&mut buffer)?;
        data.extend(&buffer[..count]);
        if let Some(head) = head(&data)? {
            break head;
        }
        if count == 0 || data.len() > MAX_HEAD {
            return Err(io::ErrorKind::InvalidData.into());
        }
    };
    if length > MAX_BODY {
        respond(&mut stream, "413 Content Too Large", "")?;
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = data.split_off(start);
    let have = body.len().min(length);
    body.resize(length, 0);
    stream.read_exact(&mut body[have..])?;
    Ok(Post { token, body, stream })
}

/// Where the body starts, how long it is, and the token. `None` until the whole head arrived.
fn head(data: &[u8]) -> io::Result<Option<(usize, usize, String)>> {
    let mut headers = [httparse::EMPTY_HEADER; 32];
    let mut request = httparse::Request::new(&mut headers);
    let parsed = request.parse(data).map_err(|_| io::ErrorKind::InvalidData)?;
    let httparse::Status::Complete(start) = parsed else { return Ok(None) };
    let find = |name: &str| {
        let header = request.headers.iter().find(|header| header.name.eq_ignore_ascii_case(name));
        header.and_then(|header| str::from_utf8(header.value).ok()).unwrap_or_default()
    };
    let length = find("content-length").parse().map_err(|_| io::ErrorKind::InvalidData)?;
    let token = find("authorization").strip_prefix("Bearer ").unwrap_or_default().to_owned();
    Ok(Some((start, length, token)))
}

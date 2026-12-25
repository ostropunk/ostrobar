//! A connection to a mail server. The encryption (TLS) is done by GLib with the system's certificates. If the
//! server's certificate isn't valid, nothing is sent, because the password could end up with somebody who
//! listens in between.

use crate::account::Server;
use gio::{
    IOErrorEnum, InputStreamRead, NetworkAddress, OutputStreamWrite, PollableInputStream, Socket,
    SocketClient, TlsClientConnection, glib::IOCondition, prelude::*,
};
use std::{
    fmt,
    io::{self, BufRead, BufReader, Read, Write},
    time::{Duration, Instant},
};

/// The longest line or literal that is read, in bytes.
const MAX_READ_BYTES: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionProblem {
    /// The connection was lost, or couldn't be made. A new one may work.
    Lost(String),
    /// The server refused. The text is the server's own.
    Refused(String),
    /// The server refused the user name or the password. The text is the server's own.
    LoginRefused(String),
    /// The password was sent, but the server closed the connection or can't let anybody in now. Nobody knows whether the
    /// password is right. Some servers do this with a wrong one, so it mustn't be sent again and again.
    LoginUndecided(String),
    /// A login has failed, and there is a pause before the next one, so the password wasn't sent. The text is about the
    /// login that failed.
    LoginPaused(String),
    /// The server has refused the password for the last time. It isn't sent again until the user asks for it.
    LoginGivenUp(String),
    /// Something that the pill has a text of its own for. This is its key in the language files.
    Explained(&'static str),
}

impl fmt::Display for ConnectionProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lost(problem)
            | Self::Refused(problem)
            | Self::LoginRefused(problem)
            | Self::LoginUndecided(problem)
            | Self::LoginPaused(problem)
            | Self::LoginGivenUp(problem) => f.write_str(problem),
            Self::Explained(key) => f.write_str(key),
        }
    }
}

impl ConnectionProblem {
    pub const KEYRING_IS_LOCKED: Self = Self::Explained("waiting_for_the_keyring");
}

impl From<io::Error> for ConnectionProblem {
    fn from(e: io::Error) -> Self {
        Self::Lost(e.to_string())
    }
}

impl From<gio::glib::Error> for ConnectionProblem {
    fn from(e: gio::glib::Error) -> Self {
        Self::Lost(e.message().to_owned())
    }
}

pub struct Connection {
    /// `None` when another `Connection` has taken over the connection.
    stream: Option<gio::IOStream>,
    socket: Socket,
    reader: BufReader<InputStreamRead<gio::InputStream>>,
    writer: OutputStreamWrite<gio::OutputStream>,
}

impl Connection {
    /// Connects to a server. `time_limit_seconds` is how long the server may be silent, in seconds.
    pub fn connect(server: &Server, time_limit_seconds: u32) -> Result<Self, ConnectionProblem> {
        let client = SocketClient::new();
        client.set_timeout(time_limit_seconds);
        client.set_tls(server.starts_with_tls);
        let connection = client.connect_to_host(&server.host, server.port, gio::Cancellable::NONE)?;
        let socket = connection.socket();
        Ok(Self::from_stream(connection.upcast(), socket))
    }

    fn from_stream(stream: gio::IOStream, socket: Socket) -> Self {
        let reader = BufReader::new(stream.input_stream().into_read());
        let writer = stream.output_stream().into_write();
        Self { stream: Some(stream), socket, reader, writer }
    }

    /// Switches the same connection to TLS. Anything the server sent before that can't be trusted, so it is
    /// thrown away.
    pub fn upgrade_to_tls(mut self, server: &Server) -> Result<Self, ConnectionProblem> {
        let plain_stream =
            self.stream.take().ok_or_else(|| ConnectionProblem::Lost("no connection".into()))?;
        let server_address = NetworkAddress::new(&server.host, server.port);
        let tls_stream = TlsClientConnection::new(&plain_stream, Some(&server_address))?;
        tls_stream.handshake(gio::Cancellable::NONE)?;
        Ok(Self::from_stream(tls_stream.upcast(), self.socket.clone()))
    }

    /// Returns whether the server says something within a certain time.
    pub fn wait_for_data(&self, time_limit: Duration) -> Result<bool, ConnectionProblem> {
        let deadline = Instant::now() + time_limit;
        let stream = self.stream.as_ref().map(IOStreamExt::input_stream);
        let stream = stream.and_then(|stream| stream.dynamic_cast::<PollableInputStream>().ok());
        loop {
            // Data that has already been read, by the buffer here or by TLS, is no longer in the socket. So
            // those are checked first.
            if !self.reader.buffer().is_empty()
                || stream.as_ref().is_some_and(PollableInputStreamExt::is_readable)
            {
                return Ok(true);
            }
            let time_left = deadline.saturating_duration_since(Instant::now());
            if time_left.is_zero() {
                return Ok(false);
            }
            let microseconds_left = i64::try_from(time_left.as_micros()).unwrap_or(i64::MAX);
            match self.socket.condition_timed_wait(IOCondition::IN, microseconds_left, gio::Cancellable::NONE)
            {
                Ok(()) => return Ok(true),
                // The socket's own time limit may be shorter than `time_limit`, so it tries again.
                Err(e) if e.matches(IOErrorEnum::TimedOut) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Reads a line. Returns it without the line break.
    pub fn read_line(&mut self) -> Result<Vec<u8>, ConnectionProblem> {
        let mut line = Vec::new();
        let byte_count = (&mut self.reader).take(MAX_READ_BYTES as u64).read_until(b'\n', &mut line)?;
        if byte_count == 0 {
            return Err(ConnectionProblem::Lost("the server closed the connection".into()));
        }
        while line.last().is_some_and(|last_byte| matches!(last_byte, b'\n' | b'\r')) {
            line.pop();
        }
        Ok(line)
    }

    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>, ConnectionProblem> {
        if count > MAX_READ_BYTES {
            return Err(ConnectionProblem::Lost("too much at once".into()));
        }
        let mut bytes = vec![0; count];
        self.reader.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), ConnectionProblem> {
        self.writer.write_all(bytes)?;
        Ok(self.writer.flush()?)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if let Some(stream) = &self.stream {
            // The connection is over even if closing it fails.
            let _ = stream.close(gio::Cancellable::NONE);
        }
    }
}

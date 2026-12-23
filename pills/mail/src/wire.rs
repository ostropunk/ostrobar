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
const MOST: usize = 100 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum Trouble {
    /// The connection was lost, or couldn't be made. A new one may work.
    Lost(String),
    /// The server refused. The text is the server's own.
    Refused(String),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Lost(why) | Self::Refused(why)) = self;
        f.write_str(why)
    }
}

impl From<io::Error> for Trouble {
    fn from(e: io::Error) -> Self {
        Self::Lost(e.to_string())
    }
}

impl From<gio::glib::Error> for Trouble {
    fn from(e: gio::glib::Error) -> Self {
        Self::Lost(e.message().to_owned())
    }
}

pub struct Wire {
    /// `None` when another `Wire` has taken over the connection.
    connection: Option<gio::IOStream>,
    socket: Socket,
    from: BufReader<InputStreamRead<gio::InputStream>>,
    to: OutputStreamWrite<gio::OutputStream>,
}

impl Wire {
    /// Connects to a server. `patience` is how long the server may be silent, in seconds.
    pub fn connect(server: &Server, patience: u32) -> Result<Self, Trouble> {
        let client = SocketClient::new();
        client.set_timeout(patience);
        client.set_tls(server.tls);
        let connection = client.connect_to_host(&server.host, server.port, gio::Cancellable::NONE)?;
        let socket = connection.socket();
        Ok(Self::over(connection.upcast(), socket))
    }

    fn over(connection: gio::IOStream, socket: Socket) -> Self {
        let from = BufReader::new(connection.input_stream().into_read());
        let to = connection.output_stream().into_write();
        Self { connection: Some(connection), socket, from, to }
    }

    /// Switches the same connection to TLS. Anything the server sent before that can't be trusted, so it is
    /// thrown away.
    pub fn secured(mut self, server: &Server) -> Result<Self, Trouble> {
        let plain = self.connection.take().ok_or_else(|| Trouble::Lost("no connection".into()))?;
        let who = NetworkAddress::new(&server.host, server.port);
        let secure = TlsClientConnection::new(&plain, Some(&who))?;
        secure.handshake(gio::Cancellable::NONE)?;
        Ok(Self::over(secure.upcast(), self.socket.clone()))
    }

    /// Returns whether the server says something within a certain time.
    pub fn hears(&self, within: Duration) -> Result<bool, Trouble> {
        let until = Instant::now() + within;
        let stream = self.connection.as_ref().map(IOStreamExt::input_stream);
        let stream = stream.and_then(|stream| stream.dynamic_cast::<PollableInputStream>().ok());
        loop {
            // Data that has already been read, by the buffer here or by TLS, is no longer in the socket. So
            // those are checked first.
            if !self.from.buffer().is_empty()
                || stream.as_ref().is_some_and(PollableInputStreamExt::is_readable)
            {
                return Ok(true);
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(false);
            }
            let left = i64::try_from(left.as_micros()).unwrap_or(i64::MAX);
            match self.socket.condition_timed_wait(IOCondition::IN, left, gio::Cancellable::NONE) {
                Ok(()) => return Ok(true),
                // The socket's own time limit may be shorter than `within`, so it tries again.
                Err(e) if e.matches(IOErrorEnum::TimedOut) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Reads a line. Returns it without the line break.
    pub fn line(&mut self) -> Result<Vec<u8>, Trouble> {
        let mut line = Vec::new();
        let read = (&mut self.from).take(MOST as u64).read_until(b'\n', &mut line)?;
        if read == 0 {
            return Err(Trouble::Lost("the server closed the connection".into()));
        }
        while line.last().is_some_and(|end| matches!(end, b'\n' | b'\r')) {
            line.pop();
        }
        Ok(line)
    }

    pub fn bytes(&mut self, count: usize) -> Result<Vec<u8>, Trouble> {
        if count > MOST {
            return Err(Trouble::Lost("too much at once".into()));
        }
        let mut all = vec![0; count];
        self.from.read_exact(&mut all)?;
        Ok(all)
    }

    pub fn write(&mut self, what: &[u8]) -> Result<(), Trouble> {
        self.to.write_all(what)?;
        Ok(self.to.flush()?)
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        if let Some(connection) = &self.connection {
            // The connection is over even if closing it fails.
            let _ = connection.close(gio::Cancellable::NONE);
        }
    }
}

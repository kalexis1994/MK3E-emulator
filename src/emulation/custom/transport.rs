//! Nonblocking stream framing only. All packet semantics belong to the ARM guest.
use super::{CustomFirmware, board_layout::MAX_PACKET};
use anyhow::{Result, ensure};
use std::{
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    time::{Duration, Instant},
};

const HEADER: usize = 6;
const TIMEOUT: Duration = Duration::from_secs(2);

pub trait CableEndpoint {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>>;
    fn detach(&mut self) -> Result<()>;
}
impl CableEndpoint for CustomFirmware {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        self.exchange(packet)
    }
    fn detach(&mut self) -> Result<()> {
        self.detach()
    }
}

pub struct VirtualCable {
    listener: TcpListener,
    peer: Option<Peer>,
}

impl VirtualCable {
    pub const PORT: u16 = 47861;

    pub fn bind(port: u16) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        Ok(Self {
            listener,
            peer: None,
        })
    }

    pub fn port(&self) -> Result<u16> {
        Ok(self.listener.local_addr()?.port())
    }

    pub fn poll(&mut self, guest: &mut impl CableEndpoint) -> Result<()> {
        if self.peer.is_none() {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(true)?;
                    stream.set_nodelay(true)?;
                    self.peer = Some(Peer::new(stream));
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
                Err(error) => return Err(error.into()),
            }
        }
        let peer = self.peer.as_mut().unwrap();
        if peer.last_exchange.elapsed() >= TIMEOUT || !peer.pump(guest)? {
            self.peer = None;
            guest.detach()?;
        }
        Ok(())
    }
}

struct Peer {
    stream: TcpStream,
    request: [u8; MAX_PACKET],
    received: usize,
    reply: Vec<u8>,
    sent: usize,
    last_exchange: Instant,
}

impl Peer {
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            request: [0; MAX_PACKET],
            received: 0,
            reply: Vec::new(),
            sent: 0,
            last_exchange: Instant::now(),
        }
    }

    /// At most one guest exchange per tick. Partial reads and writes resume
    /// on the next repaint without blocking the keyboard or accumulating frames.
    fn pump(&mut self, guest: &mut impl CableEndpoint) -> Result<bool> {
        if self.reply.is_empty() {
            loop {
                let end = if self.received < HEADER {
                    HEADER
                } else {
                    HEADER + u16::from_le_bytes([self.request[4], self.request[5]]) as usize
                };
                if end > MAX_PACKET {
                    return Ok(false);
                }
                if self.received == end {
                    self.reply = guest.exchange(&self.request[..end])?;
                    self.received = 0;
                    self.last_exchange = Instant::now();
                    break;
                }
                match self.stream.read(&mut self.request[self.received..end]) {
                    Ok(0) => return Ok(false),
                    Ok(n) => self.received += n,
                    Err(error) => return Ok(error.kind() == ErrorKind::WouldBlock),
                }
            }
        }
        ensure!(self.sent < self.reply.len(), "Invalid guest reply");
        match self.stream.write(&self.reply[self.sent..]) {
            Ok(0) => return Ok(false),
            Ok(n) => self.sent += n,
            Err(error) => return Ok(error.kind() == ErrorKind::WouldBlock),
        }
        if self.sent == self.reply.len() {
            if self.reply[3] == 255 {
                return Ok(false);
            }
            self.sent = 0;
            self.reply.clear();
        }
        Ok(true)
    }
}

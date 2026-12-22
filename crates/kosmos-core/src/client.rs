// SPDX-License-Identifier: LicenseRef-MOL-1.0
//! The front end's side of the socket.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::demo::Demo;
use crate::proto::{ErrorCode, Request, Response, MAX_LINE, PROTOCOL};

/// Whoever answers requests: the service, or the demo without one.
pub trait Service: Send {
    fn call(&mut self, request: &Request) -> Response;
}

/// Cheap to clone; calls block and take turns.
#[derive(Clone)]
pub struct Client(Arc<Mutex<Box<dyn Service>>>);

impl Client {
    pub fn new(service: impl Service + 'static) -> Self {
        Self(Arc::new(Mutex::new(Box::new(service))))
    }

    pub fn demo() -> Self {
        Self::new(Demo::default())
    }

    pub fn connect(socket: &Path) -> Self {
        Self::new(Socket {
            path: socket.to_owned(),
            stream: None,
        })
    }

    pub fn call(&self, request: &Request) -> Response {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .call(request)
    }
}

struct Socket {
    path: std::path::PathBuf,
    stream: Option<BufReader<UnixStream>>,
}

fn unreachable(e: impl std::fmt::Display) -> Box<Response> {
    Box::new(Response::Error {
        code: ErrorCode::Unreachable,
        detail: e.to_string(),
    })
}

impl Socket {
    fn open(&self) -> Result<BufReader<UnixStream>, Box<Response>> {
        let s = UnixStream::connect(&self.path).map_err(unreachable)?;
        // Joining a wireless network takes longest.
        s.set_read_timeout(Some(Duration::from_secs(90)))
            .map_err(unreachable)?;
        let mut s = BufReader::new(s);
        match exchange(&mut s, &Request::Hello { protocol: PROTOCOL })? {
            Response::Hello {
                protocol: PROTOCOL, ..
            } => Ok(s),
            _ => Err(Box::new(Response::Error {
                code: ErrorCode::Protocol,
                detail: String::new(),
            })),
        }
    }
}

fn exchange(s: &mut BufReader<UnixStream>, request: &Request) -> Result<Response, Box<Response>> {
    let mut line = serde_json::to_vec(request).map_err(unreachable)?;
    line.push(b'\n');
    s.get_mut().write_all(&line).map_err(unreachable)?;
    // The request may hold passwords.
    line.fill(0);
    std::hint::black_box(&line);
    let mut answer = Vec::new();
    s.by_ref()
        .take(MAX_LINE as u64)
        .read_until(b'\n', &mut answer)
        .map_err(unreachable)?;
    if answer.last() != Some(&b'\n') {
        return Err(unreachable("closed"));
    }
    serde_json::from_slice(&answer).map_err(|e| {
        Box::new(Response::Error {
            code: ErrorCode::Protocol,
            detail: e.to_string(),
        })
    })
}

impl Service for Socket {
    fn call(&mut self, request: &Request) -> Response {
        // After a restart of the service the first try fails; asking twice
        // is only safe for what changes nothing.
        let retry = matches!(
            request,
            Request::Machine | Request::Status { .. } | Request::Review { .. }
        );
        for attempt in 0..2 {
            if self.stream.is_none() {
                match self.open() {
                    Ok(s) => self.stream = Some(s),
                    Err(e) => return *e,
                }
            }
            let Some(s) = self.stream.as_mut() else { break };
            match exchange(s, request) {
                Ok(r) => return r,
                Err(e) => {
                    self.stream = None;
                    if !retry || attempt == 1 {
                        return *e;
                    }
                }
            }
        }
        *unreachable("closed")
    }
}

//! A pretend BERNINA service with a machine behind it, listening on a port
//! of its own on this computer: answers as a B 590 does, or as a script
//! says, and keeps every message it was sent.

use super::{MAGIC, Reply, put, take};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What it does about a message.
pub enum Act {
    /// Write these, each by itself with a moment after it.
    Say(Vec<Vec<u8>>),
    /// Leave it unanswered.
    Nothing,
    HangUp,
}

/// The block a reply comes in.
pub fn reply(name: &str, fields: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = super::message(name, fields, &[]);
    b[0] = 4;
    b
}

pub fn mode(name: &str, busy: &str) -> Vec<u8> {
    reply(
        "MachineMode",
        &[
            ("Mode", name.as_bytes()),
            ("EbyRunningAllowed", busy.as_bytes()),
        ],
    )
}

pub fn status(code: i32) -> Vec<u8> {
    let ok: &[u8] = if code == 0 { b"true" } else { b"false" };
    reply(
        "Status",
        &[("Result", ok), ("Message", &code.to_le_bytes())],
    )
}

/// Whether the design a `FileExist` asks about is there, said as the
/// machine says it.
pub fn exists(message: &[u8], found: bool) -> Vec<u8> {
    let path = path_of(message)
        .to_uppercase()
        .replace("STITCHOUT\\", "stitchOut/");
    let found: &[u8] = if found { b"true" } else { b"false" };
    reply(
        "FileExistResult",
        &[("FileName", path.as_bytes()), ("FileFound", found)],
    )
}

fn command(message: &[u8]) -> Option<Reply> {
    let mut b = message.get(7..)?.strip_prefix(&MAGIC)?;
    Reply::parse(take(&mut b)?)
}

/// The command a message carries, by name.
pub fn name_of(message: &[u8]) -> String {
    command(message).map(|c| c.name).unwrap_or_default()
}

/// The path a message is about.
pub fn path_of(message: &[u8]) -> String {
    command(message)
        .and_then(|c| Some(c.text("Path")?.to_string()))
        .unwrap_or_default()
}

/// A pretend machine. It listens until the program ends.
#[derive(Clone)]
pub struct Pretend {
    port: u16,
    received: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl Pretend {
    /// One that does what `script` says of each message (its place in the
    /// connection, from 0, and the message).
    pub fn new(mut script: impl FnMut(usize, &[u8]) -> Act + Send + 'static) -> Pretend {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of its own");
        let port = listener.local_addr().expect("its address").port();
        let received: Arc<Mutex<Vec<Vec<u8>>>> = Default::default();
        let log = received.clone();
        std::thread::spawn(move || {
            // (One program at a time, as the real one.)
            for mut s in listener.incoming().flatten() {
                for k in 0.. {
                    let Some(m) = read_message(&mut s) else { break };
                    log.lock().unwrap().push(m.clone());
                    match script(k, &m) {
                        Act::HangUp => break,
                        Act::Nothing => {}
                        Act::Say(parts) => {
                            for p in parts {
                                let _ = s.write_all(&p);
                                let _ = s.flush();
                                std::thread::sleep(Duration::from_millis(5));
                            }
                        }
                    }
                }
            }
        });
        Pretend { port, received }
    }

    /// A B 590 ready for a design, with these on it already (as paths).
    pub fn b590(on_it: &[&str]) -> Pretend {
        let mut on_it: Vec<String> = on_it.iter().map(|n| n.to_uppercase()).collect();
        Pretend::new(move |_, m| {
            let path = path_of(m).to_uppercase();
            Act::Say(vec![match name_of(m).as_str() {
                "GetMachineMode" => mode("Embroidery", "false"),
                "FileExist" => exists(m, on_it.contains(&path)),
                "StoreFile" => {
                    on_it.push(path);
                    status(0)
                }
                _ => status(1),
            }])
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Every message it was sent, whole.
    pub fn received(&self) -> Vec<Vec<u8>> {
        self.received.lock().unwrap().clone()
    }

    /// The commands it was sent, by name.
    pub fn commands(&self) -> Vec<String> {
        self.received().iter().map(|m| name_of(m)).collect()
    }
}

fn read_message(s: &mut TcpStream) -> Option<Vec<u8>> {
    let mut m = vec![0; 7];
    s.read_exact(&mut m).ok()?;
    let len = u32::from_le_bytes(m[3..7].try_into().ok()?) as usize;
    m.resize(7 + len, 0);
    s.read_exact(&mut m[7..]).ok()?;
    Some(m)
}

/// A block with this raw command in it.
pub fn block(command: &[u8]) -> Vec<u8> {
    let mut b = vec![4, 0, 1];
    b.extend_from_slice(&(command.len() as i32 + 8).to_le_bytes());
    b.extend_from_slice(&MAGIC);
    put(&mut b, command);
    b
}

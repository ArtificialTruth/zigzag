//! Sending a design to a BERNINA B 590 on its USB cable.
//!
//! The machine doesn't show up as a drive. BERNINA's Windows service, the
//! Universal Communication Server (installed with ARTlink), talks to it over
//! USB and passes messages on from programs on the same computer, over TCP
//! on [`PORT`]. The port is only open while the service runs and the
//! machine asks for it, and one program is served at a time. This is a
//! client for those messages, worked out for interoperability and written
//! from a description of them. The questions, a refusal and an accepted
//! design were seen on a real B 590; other models haven't been tried.
//!
//! - A block sent: `FF 00 01`, the length of the rest, `AA 77 23 55`, the
//!   length of the command, the command. A block received is the same but
//!   for its first three bytes: the connection's number, an error flag, and
//!   1 on a message's last block. Numbers are 32-bit, little-endian.
//! - A command: its name, the length of its fields, the fields (each a name
//!   and a value), then data that runs to the end and isn't in that length.
//!   Names and values have their length in front.
//! - `GetMachineMode` answers `MachineMode`; `FileExist` answers
//!   `FileExistResult`; `StoreFile` answers `Status`, and the machine opens
//!   the design on its screen.
//!
//! Sending always asks the mode, then whether the name is taken, and only
//! then stores the design, once. Nothing is sent again by itself, and
//! nothing here deletes, renames or replaces what's on the machine.

use super::SendStop;
use crate::i18n;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

/// Where BERNINA's service listens, on this computer only.
pub const PORT: u16 = 58104;

/// The most stitches and colors a design may have. BERNINA's own software
/// stops at 120,000 and 128 for some models and at 300,000 and 256 for
/// others. Which the B 590 is among isn't known, so these are the lower.
pub const MAX_STITCHES: usize = 120_000;
pub const MAX_COLORS: usize = 128;

/// The longest message read, and the largest design sent (far past
/// [`MAX_STITCHES`]), bytes.
const MAX_BYTES: usize = 10_000_000;

const MAGIC: [u8; 4] = [0xAA, 0x77, 0x23, 0x55];

/// The folder on the machine a design to sew goes in.
const FOLDER: &str = "stitchOut";

/// Why a design didn't go. Each says what happened and what to do:
/// `Display` in English (the command line, agents), [`Error::shown`] in the
/// language in use.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// Nothing listens on the port.
    NoService,
    /// The connection couldn't be made for another reason.
    Unreachable(String),
    /// Connected, but the first question got no answer.
    InUse,
    /// A later question got no answer in time.
    NoAnswer,
    /// The connection ended before the design was sent.
    Lost,
    /// The connection ended while the design was sent, or after it.
    LostSending,
    /// The design was sent, and no answer came in time.
    NoReceipt,
    /// The design was sent, and the answer to it can't be read.
    BadReceipt,
    /// Set to sew, not to embroider.
    SewingMode,
    /// In some other mode, by its name.
    OtherMode(String),
    Busy,
    /// A design by this name (without `.exp`) is on the machine.
    NameTaken(String),
    TooManyStitches(usize),
    TooManyColors(usize),
    TooLarge,
    Empty,
    /// The machine refused, with its code if it gave one.
    Refused(Option<i32>),
    /// The service's own error flag was set.
    ServiceError,
    BadReply,
    ReplyTooLong,
    /// A reply split over several blocks: never seen, so not read.
    SplitReply,
    Stopped,
}

impl Error {
    /// The message in English, its values as `{name}`.
    fn template(&self) -> &'static str {
        match self {
            Error::NoService => {
                "Can't reach the machine. Check that it's on and that its USB cable is plugged in, and that BERNINA's Universal Communication Server (installed with ARTlink) is running on this computer."
            }
            Error::Unreachable(_) => {
                "Can't connect to BERNINA's Universal Communication Server on this computer: {error}. Restart the computer and try again."
            }
            Error::InUse => {
                "The machine doesn't answer. Another program is probably using it: quit ARTlink and other BERNINA programs, then try again."
            }
            Error::NoAnswer => {
                "The machine stopped answering, so nothing was sent. Check that it's on and not showing a message, then try again."
            }
            Error::Lost => {
                "The connection to the machine was lost before the design was sent. Check the USB cable and try again."
            }
            Error::LostSending => {
                "The connection to the machine was lost while sending. The design may or may not have arrived: look for it on the machine before sending it again."
            }
            Error::NoReceipt => {
                "The machine didn't confirm the design in time. It may or may not have arrived: look for it on the machine before sending it again."
            }
            Error::BadReceipt => {
                "The machine's answer to the design couldn't be read. The design may or may not have arrived: look for it on the machine before sending it again."
            }
            Error::SewingMode => {
                "The machine is set to sewing. Switch it to embroidery and try again."
            }
            Error::OtherMode(_) => {
                "The machine isn't ready for embroidery (it reports “{mode}”). Switch it to embroidery and try again."
            }
            Error::Busy => {
                "The machine is busy. Wait until it's done, or stop what it's doing, then try again."
            }
            Error::NameTaken(_) => {
                "There's already a design called {name} on the machine, and ZigZag doesn't replace it. Send this one under another name."
            }
            Error::TooManyStitches(_) => {
                "The design has {count} stitches, more than the {limit} ZigZag sends to this machine. Split it into smaller designs."
            }
            Error::TooManyColors(_) => {
                "The design has {count} color blocks, more than the {limit} ZigZag sends to this machine. Use fewer, or split the design."
            }
            Error::TooLarge => {
                "The design's file is too large to send. Split it into smaller designs."
            }
            Error::Empty => "There's nothing to sew yet.",
            Error::Refused(None) => {
                "The machine refused the design without saying why. Turn it off and on, then try again."
            }
            Error::Refused(Some(code)) => refusal(*code),
            Error::ServiceError => {
                "BERNINA's Universal Communication Server reported an error. Unplug the USB cable, plug it in again, and try again."
            }
            Error::BadReply => {
                "The machine's answer couldn't be read, so nothing was sent. This may be a model or firmware ZigZag doesn't know. Export the design to a USB stick instead."
            }
            Error::ReplyTooLong => {
                "The machine's answer was too long to be right, so nothing was sent. Turn the machine off and on, then try again."
            }
            Error::SplitReply => {
                "The machine's answer came in several parts, which ZigZag can't read yet, so nothing was sent. Export the design to a USB stick instead."
            }
            Error::Stopped => "Stopped",
        }
    }

    fn fill(&self, template: &str) -> String {
        let (count, limit);
        let args: &[(&str, &dyn fmt::Display)] = match self {
            Error::Unreachable(e) => &[("error", e)],
            Error::OtherMode(m) => &[("mode", m)],
            Error::NameTaken(n) => &[("name", n)],
            Error::TooManyStitches(n) => {
                (count, limit) = (*n, MAX_STITCHES);
                &[("count", &count), ("limit", &limit)]
            }
            Error::TooManyColors(n) => {
                (count, limit) = (*n, MAX_COLORS);
                &[("count", &count), ("limit", &limit)]
            }
            Error::Refused(Some(code)) => &[("code", code)],
            _ => &[],
        };
        i18n::format(template, args)
    }

    /// The message in the language in use.
    pub fn shown(&self) -> String {
        self.fill(i18n::tr(self.template()))
    }

    /// The design may be on the machine all the same.
    pub fn unconfirmed(&self) -> bool {
        matches!(
            self,
            Error::LostSending | Error::NoReceipt | Error::BadReceipt
        )
    }

    /// Every message there is, for translating (see `studio/language.rs`).
    pub fn messages() -> Vec<&'static str> {
        use Error::*;
        let s = String::new;
        let mut all: Vec<&str> = [
            NoService,
            Unreachable(s()),
            InUse,
            NoAnswer,
            Lost,
            LostSending,
            NoReceipt,
            BadReceipt,
            SewingMode,
            OtherMode(s()),
            Busy,
            NameTaken(s()),
            TooManyStitches(0),
            TooManyColors(0),
            TooLarge,
            Empty,
            Refused(None),
            ServiceError,
            BadReply,
            ReplyTooLong,
            SplitReply,
            Stopped,
        ]
        .iter()
        .map(Error::template)
        .collect();
        all.extend((0..=26).map(refusal));
        let mut seen = std::collections::HashSet::new();
        all.retain(|m| seen.insert(*m));
        all
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.fill(self.template()))
    }
}

impl std::error::Error for Error {}

/// What a refusal with this code means for the person. (14, a name that's
/// taken, is [`Error::NameTaken`].)
fn refusal(code: i32) -> &'static str {
    match code {
        25 => {
            "The machine doesn't take designs on the screen it's showing. Open the screen that shows the folders with designs on the machine and try again."
        }
        // The design or the message about it.
        1 | 2 | 5 | 9 | 10 => {
            "The machine couldn't read the design (code {code}). Export it to a USB stick instead."
        }
        // Writing it to its memory.
        6 | 8 | 12 | 13 | 15 | 19 | 20 | 21 => {
            "The machine couldn't save the design (code {code}). Its memory may be full: make room on it, then try again."
        }
        // The place it goes.
        7 | 16 | 17 | 23 => {
            "The machine couldn't find the folder the design goes in (code {code}). Turn it off and on, then try again."
        }
        _ => {
            "The machine refused the design (code {code}). Turn it off and on, then try again. If that doesn't help, export the design to a USB stick."
        }
    }
}

/// What the machine calls a code, in English: for the command line.
pub fn code_name(code: i32) -> Option<&'static str> {
    const NAMES: [&str; 26] = [
        "ok",
        "command syntax",
        "XML format",
        "undefined",
        "unknown",
        "data id tag",
        "data read",
        "object not found",
        "object write",
        "object data syntax",
        "object type",
        "file delete",
        "file create",
        "file write",
        "file exists",
        "file rename",
        "file not found",
        "path not found",
        "icon not available",
        "file system access",
        "device load",
        "device has no name",
        "folder exists",
        "folder not found",
        "folder not empty",
        "not allowed",
    ];
    NAMES.get(usize::try_from(code).ok()?).copied()
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// One command as the block that's sent.
fn message(name: &str, fields: &[(&str, &[u8])], data: &[u8]) -> Vec<u8> {
    let mut f = Vec::new();
    for (k, v) in fields {
        put(&mut f, k.as_bytes());
        put(&mut f, v);
    }
    let mut command = Vec::with_capacity(name.len() + f.len() + data.len() + 8);
    put(&mut command, name.as_bytes());
    put(&mut command, &f);
    command.extend_from_slice(data);
    let mut out = Vec::with_capacity(command.len() + 15);
    out.extend_from_slice(&[0xFF, 0, 1]);
    out.extend_from_slice(&(command.len() as i32 + 8).to_le_bytes());
    out.extend_from_slice(&MAGIC);
    put(&mut out, &command);
    out
}

fn mode_message() -> Vec<u8> {
    message("GetMachineMode", &[], &[])
}

/// A design ready to send: its name on the machine and its files, checked
/// against what the machine takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Package {
    name: String,
    exp: Vec<u8>,
    inf: Option<Vec<u8>>,
    stitches: usize,
    colors: usize,
}

impl Package {
    /// `name` without `.exp`: made one the machine shows ([`machine_name`]),
    /// which [`Package::name`] then tells.
    pub fn new(name: &str, exp: Vec<u8>, inf: Option<Vec<u8>>) -> Result<Package, Error> {
        let (stitches, colors) = count(&exp);
        if stitches == 0 {
            return Err(Error::Empty);
        }
        if stitches > MAX_STITCHES {
            return Err(Error::TooManyStitches(stitches));
        }
        if colors > MAX_COLORS {
            return Err(Error::TooManyColors(colors));
        }
        if exp.len() + inf.as_ref().map_or(0, Vec::len) > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(Package {
            name: machine_name(name),
            exp,
            inf,
            stitches,
            colors,
        })
    }

    /// From the files `formats::write_format_with` and `companions` made.
    pub fn from_files(name: &str, files: Vec<(&str, Vec<u8>)>) -> Result<Package, Error> {
        let (mut exp, mut inf) = (Vec::new(), None);
        for (ext, bytes) in files {
            match ext {
                "exp" => exp = bytes,
                "inf" => inf = Some(bytes),
                _ => {}
            }
        }
        Package::new(name, exp, inf)
    }

    /// Its name on the machine, without `.exp`.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn stitches(&self) -> usize {
        self.stitches
    }

    pub fn colors(&self) -> usize {
        self.colors
    }

    /// Where it goes on the machine.
    pub fn path(&self) -> String {
        format!("{FOLDER}\\{}.exp", self.name)
    }

    fn exists_message(&self) -> Vec<u8> {
        message("FileExist", &[("Path", self.path().as_bytes())], &[])
    }

    /// The message that stores it.
    pub fn store_message(&self) -> Vec<u8> {
        let path = self.path();
        let mut fields: Vec<(&str, &[u8])> =
            vec![("Path", path.as_bytes()), ("Action", b"stitchout")];
        if let Some(inf) = &self.inf {
            fields.push(("DesignInfo", inf));
        }
        message("StoreFile", &fields, &self.exp)
    }
}

/// The stitches and colors in an EXP, as the machine meets them: a stop
/// begins a new color.
fn count(exp: &[u8]) -> (usize, usize) {
    let (mut stitches, mut colors, mut i) = (0, 1, 0);
    while i + 1 < exp.len() {
        if exp[i] == 0x80 {
            colors += usize::from(exp[i + 1] == 0x01);
            i += 4;
        } else {
            stitches += 1;
            i += 2;
        }
    }
    (stitches, colors)
}

/// A name the machine shows: [`super::usb::machine_name`]'s, with letters
/// that have a plain spelling written that way first (`Blå` is `Blaa`).
/// Whether it takes others hasn't been tried.
pub fn machine_name(name: &str) -> String {
    let mut plain = String::with_capacity(name.len());
    for c in name.chars() {
        let s = match c {
            'æ' | 'ä' => "ae",
            'Æ' | 'Ä' => "Ae",
            'ø' | 'ö' | 'œ' => "oe",
            'Ø' | 'Ö' | 'Œ' => "Oe",
            'å' => "aa",
            'Å' => "Aa",
            'ü' => "ue",
            'Ü' => "Ue",
            'ß' => "ss",
            'à' | 'á' | 'â' | 'ã' => "a",
            'À' | 'Á' | 'Â' | 'Ã' => "A",
            'ç' => "c",
            'Ç' => "C",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'È' | 'É' | 'Ê' | 'Ë' => "E",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'Ì' | 'Í' | 'Î' | 'Ï' => "I",
            'ñ' => "n",
            'Ñ' => "N",
            'ò' | 'ó' | 'ô' | 'õ' => "o",
            'Ò' | 'Ó' | 'Ô' | 'Õ' => "O",
            'ù' | 'ú' | 'û' => "u",
            'Ù' | 'Ú' | 'Û' => "U",
            // (A letter and its accent apart, as a Mac names files.)
            '\u{300}'..='\u{36F}' => "",
            c => {
                plain.push(c);
                continue;
            }
        };
        plain.push_str(s);
    }
    super::usb::machine_name(&plain)
}

/// Another name to offer when `name` is taken: `badge-2`, `badge-3`…, as
/// long as the machine's names can be.
pub fn next_name(name: &str) -> String {
    let (base, k) = match name.rsplit_once('-') {
        Some((b, k)) if !b.is_empty() && !k.starts_with('0') => k
            .parse::<u16>()
            .map_or((name, 2), |k| (b, u32::from(k) + 1)),
        _ => (name, 2),
    };
    let end = format!("-{k}");
    let base: String = base.chars().take(24 - end.len()).collect();
    format!("{base}{end}")
}

/// A reply's name and fields.
#[derive(Debug, PartialEq)]
struct Reply {
    name: String,
    fields: Vec<(String, Vec<u8>)>,
}

/// Take a length and that many bytes off the front.
fn take<'a>(b: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (len, rest) = b.split_first_chunk::<4>()?;
    let (v, rest) = rest.split_at_checked(usize::try_from(i32::from_le_bytes(*len)).ok()?)?;
    *b = rest;
    Some(v)
}

impl Reply {
    fn parse(mut command: &[u8]) -> Option<Reply> {
        let name = String::from_utf8(take(&mut command)?.to_vec()).ok()?;
        let mut f = take(&mut command)?;
        let mut fields = Vec::new();
        while !f.is_empty() {
            let k = String::from_utf8(take(&mut f)?.to_vec()).ok()?;
            fields.push((k, take(&mut f)?.to_vec()));
        }
        Some(Reply { name, fields })
    }

    fn get(&self, key: &str) -> Option<&[u8]> {
        self.fields
            .iter()
            .find(|f| f.0 == key)
            .map(|f| f.1.as_slice())
    }

    fn text(&self, key: &str) -> Option<&str> {
        std::str::from_utf8(self.get(key)?).ok()
    }

    fn is(&self, key: &str) -> Option<bool> {
        match self.text(key)? {
            s if s.eq_ignore_ascii_case("true") => Some(true),
            s if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        }
    }

    /// A `Status`'s code (a number, not text).
    fn code(&self) -> Option<i32> {
        Some(i32::from_le_bytes(self.get("Message")?.try_into().ok()?))
    }

    fn refused(&self) -> Option<Error> {
        (self.name == "Status" && self.is("Result") == Some(false))
            .then(|| Error::Refused(self.code()))
    }
}

/// Why no reply could be had, before what that means is known: it depends
/// on what was asked.
#[derive(Debug, PartialEq)]
enum Broken {
    Closed,
    TimedOut,
    Bad(Error),
}

/// Fill `buf`, however many reads it takes, by `until`.
fn read_by(s: &mut TcpStream, buf: &mut [u8], until: Instant) -> Result<(), Broken> {
    let mut at = 0;
    while at < buf.len() {
        let left = until.saturating_duration_since(Instant::now());
        // (A timeout of nothing at all is refused.)
        if left < Duration::from_millis(1) {
            return Err(Broken::TimedOut);
        }
        s.set_read_timeout(Some(left)).map_err(|_| Broken::Closed)?;
        match s.read(&mut buf[at..]) {
            Ok(0) => return Err(Broken::Closed),
            Ok(n) => at += n,
            Err(e) => match e.kind() {
                ErrorKind::Interrupted => {}
                ErrorKind::WouldBlock | ErrorKind::TimedOut => return Err(Broken::TimedOut),
                _ => return Err(Broken::Closed),
            },
        }
    }
    Ok(())
}

/// The next block, exactly as long as it says it is.
fn read_reply(s: &mut TcpStream, until: Instant) -> Result<Reply, Broken> {
    let bad = || Broken::Bad(Error::BadReply);
    let mut head = [0u8; 7];
    read_by(s, &mut head, until)?;
    let len = i32::from_le_bytes([head[3], head[4], head[5], head[6]]);
    let len = usize::try_from(len)
        .ok()
        .filter(|&n| n >= 8)
        .ok_or_else(bad)?;
    if len > MAX_BYTES {
        return Err(Broken::Bad(Error::ReplyTooLong));
    }
    let mut body = vec![0; len];
    read_by(s, &mut body, until)?;
    if head[2] != 1 {
        return Err(Broken::Bad(Error::SplitReply));
    }
    let failed = head[1] != 0;
    let reply = body
        .strip_prefix(&MAGIC)
        .and_then(|mut b| take(&mut b).filter(|_| b.is_empty()))
        .and_then(Reply::parse);
    match reply {
        // (A refusal says more than the flag does.)
        Some(r) if !failed || r.refused().is_some() => Ok(r),
        _ if failed => Err(Broken::Bad(Error::ServiceError)),
        _ => Err(bad()),
    }
}

/// The machine's mode, as it reports it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub name: String,
    /// It's in the middle of something, if it says.
    pub busy: Option<bool>,
}

impl Mode {
    /// Why it doesn't take a design now, if it doesn't.
    pub fn problem(&self) -> Option<Error> {
        match self.name.as_str() {
            "Embroidery" => match self.busy {
                Some(false) => None,
                Some(true) => Some(Error::Busy),
                None => Some(Error::BadReply),
            },
            "Sewing" => Some(Error::SewingMode),
            other => Some(Error::OtherMode(other.chars().take(40).collect())),
        }
    }
}

/// The way to the service, and how long it's given to answer.
#[derive(Clone, Copy, Debug)]
pub struct Client {
    port: u16,
    question: Duration,
    /// For the design, besides what its size takes.
    design: Duration,
}

impl Default for Client {
    fn default() -> Client {
        Client {
            port: PORT,
            question: Duration::from_secs(5),
            design: Duration::from_secs(30),
        }
    }
}

impl Client {
    /// Another port on this computer: a pretend machine's.
    pub fn on_port(port: u16) -> Client {
        Client {
            port,
            ..Client::default()
        }
    }

    /// Give up on a question after `question`, and on a design after
    /// `design` and the time its size takes.
    pub fn waiting(self, question: Duration, design: Duration) -> Client {
        Client {
            question,
            design,
            ..self
        }
    }

    fn connect(&self) -> Result<TcpStream, Error> {
        // (Never another computer. Windows takes two seconds to say that
        // nothing listens.)
        let to = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let s = TcpStream::connect_timeout(&to, Duration::from_secs(5)).map_err(|e| {
            match e.kind() {
                ErrorKind::ConnectionRefused | ErrorKind::TimedOut => Error::NoService,
                _ => Error::Unreachable(e.to_string()),
            }
        })?;
        let _ = s.set_nodelay(true);
        Ok(s)
    }

    /// Ask something that changes nothing, and wait for the reply called
    /// `answer`, passing over others. Without one, it's `silent` or, if the
    /// connection ended, `closed`.
    fn ask(
        &self,
        s: &mut TcpStream,
        message: &[u8],
        answer: &str,
        silent: Error,
        closed: Error,
    ) -> Result<Reply, Error> {
        let until = Instant::now() + self.question;
        let sent = s
            .set_write_timeout(Some(self.question))
            .and_then(|()| s.write_all(message));
        if sent.is_err() {
            return Err(closed);
        }
        loop {
            let r = read_reply(s, until).map_err(|b| match b {
                Broken::Closed => closed.clone(),
                Broken::TimedOut => silent.clone(),
                Broken::Bad(e) => e,
            })?;
            if r.name == answer {
                return Ok(r);
            }
            if let Some(e) = r.refused() {
                return Err(e);
            }
        }
    }

    fn mode_on(&self, s: &mut TcpStream) -> Result<Mode, Error> {
        let r = self.ask(
            s,
            &mode_message(),
            "MachineMode",
            Error::InUse,
            Error::InUse,
        )?;
        Ok(Mode {
            name: r.text("Mode").ok_or(Error::BadReply)?.to_string(),
            busy: r.is("EbyRunningAllowed"),
        })
    }

    /// Ask the machine's mode, and nothing else.
    pub fn mode(&self) -> Result<Mode, Error> {
        self.mode_on(&mut self.connect()?)
    }

    /// Store `design` on the machine, which opens it on its screen: if the
    /// machine is ready and has none by that name. `sending` is called as
    /// the design starts to go; from there `stop` no longer stops it.
    pub fn send(
        &self,
        design: &Package,
        stop: &SendStop,
        sending: impl FnOnce(),
    ) -> Result<(), Error> {
        let go_on = || {
            if stop.requested() {
                Err(Error::Stopped)
            } else {
                Ok(())
            }
        };
        go_on()?;
        let mut s = self.connect()?;
        go_on()?;
        if let Some(e) = self.mode_on(&mut s)?.problem() {
            return Err(e);
        }
        go_on()?;
        let r = self.ask(
            &mut s,
            &design.exists_message(),
            "FileExistResult",
            Error::NoAnswer,
            Error::Lost,
        )?;
        // (The answer has to be about this design: it comes back in
        // capitals, with the slash the other way.)
        let same = r
            .text("FileName")
            .is_some_and(|n| n.replace('/', "\\").eq_ignore_ascii_case(&design.path()));
        match r.is("FileFound") {
            Some(false) if same => {}
            Some(true) if same => return Err(Error::NameTaken(design.name.clone())),
            _ => return Err(Error::BadReply),
        }
        go_on()?;
        sending();
        self.store(&mut s, design)
    }

    /// Once, whatever comes of it: when it isn't known whether the design
    /// arrived, the person looks.
    fn store(&self, s: &mut TcpStream, design: &Package) -> Result<(), Error> {
        let message = design.store_message();
        // (A kilobyte takes well under a tenth of a second.)
        let limit = self.design + Duration::from_millis(message.len() as u64 / 20);
        let until = Instant::now() + limit;
        s.set_write_timeout(Some(limit))
            .and_then(|()| s.write_all(&message))
            .map_err(|_| Error::LostSending)?;
        loop {
            let r = read_reply(s, until).map_err(|b| match b {
                Broken::Closed => Error::LostSending,
                Broken::TimedOut => Error::NoReceipt,
                Broken::Bad(_) => Error::BadReceipt,
            })?;
            if r.name != "Status" {
                continue;
            }
            return match (r.is("Result"), r.code()) {
                (Some(true), Some(0) | None) => Ok(()),
                (Some(false), Some(14)) => Err(Error::NameTaken(design.name.clone())),
                (Some(false), code) => Err(Error::Refused(code)),
                _ => Err(Error::BadReceipt),
            };
        }
    }
}

/// A pretend machine, for tests here and in the studio.
pub mod sim;

#[cfg(test)]
mod tests;

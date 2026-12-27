use super::sim::{self, Act, Pretend};
use super::*;
use crate::machine::SendStop;

/// Bytes seen on the wire, as hex.
fn hex(s: &str) -> Vec<u8> {
    s.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

const MODE: &str = "04 00 01 4F 00 00 00 AA 77 23 55 47 00 00 00 0B 00 00 00 4D 61 63 68 69 6E 65 4D 6F 64 65 34 00 00 00 04 00 00 00 4D 6F 64 65 0A 00 00 00 45 6D 62 72 6F 69 64 65 72 79 11 00 00 00 45 62 79 52 75 6E 6E 69 6E 67 41 6C 6C 6F 77 65 64 05 00 00 00 66 61 6C 73 65";
const NOT_THERE: &str = "04 00 01 5E 00 00 00 AA 77 23 55 56 00 00 00 0F 00 00 00 46 69 6C 65 45 78 69 73 74 52 65 73 75 6C 74 3F 00 00 00 08 00 00 00 46 69 6C 65 4E 61 6D 65 19 00 00 00 73 74 69 74 63 68 4F 75 74 2F 5A 49 47 5A 41 47 5F 54 45 53 54 2E 45 58 50 09 00 00 00 46 69 6C 65 46 6F 75 6E 64 05 00 00 00 66 61 6C 73 65";
const ACCEPTED: &str = "04 00 01 3B 00 00 00 AA 77 23 55 33 00 00 00 06 00 00 00 53 74 61 74 75 73 25 00 00 00 06 00 00 00 52 65 73 75 6C 74 04 00 00 00 74 72 75 65 07 00 00 00 4D 65 73 73 61 67 65 04 00 00 00 00 00 00 00";
const REFUSED: &str = "04 00 01 3C 00 00 00 AA 77 23 55 34 00 00 00 06 00 00 00 53 74 61 74 75 73 26 00 00 00 06 00 00 00 52 65 73 75 6C 74 05 00 00 00 66 61 6C 73 65 07 00 00 00 4D 65 73 73 61 67 65 04 00 00 00 19 00 00 00";

/// Two stitches, and a color's record.
fn design() -> Package {
    Package::new("zigzag_test", vec![1, 2, 3, 4], Some(b"inf".to_vec())).unwrap()
}

/// One that doesn't wait long for what never comes.
fn client(m: &Pretend) -> Client {
    Client::on_port(m.port()).waiting(Duration::from_millis(400), Duration::from_millis(400))
}

fn send(m: &Pretend) -> Result<(), Error> {
    client(m).send(&design(), &SendStop::default(), || {})
}

/// A machine that answers each message in turn with one of these.
fn answers(parts: Vec<Act>) -> Pretend {
    let mut parts = parts.into_iter();
    Pretend::new(move |_, _| parts.next().unwrap_or(Act::Nothing))
}

fn say(bytes: Vec<u8>) -> Act {
    Act::Say(vec![bytes])
}

/// Answers the two questions as the real one did, then this.
fn then(last: Act) -> Pretend {
    answers(vec![say(hex(MODE)), say(hex(NOT_THERE)), last])
}

/// The design was sent once, and nothing after it.
fn stored_once(m: &Pretend) {
    // (Long enough for one sent again to show.)
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(m.commands(), ["GetMachineMode", "FileExist", "StoreFile"]);
}

fn never_stored(m: &Pretend) {
    std::thread::sleep(Duration::from_millis(50));
    assert!(
        !m.commands().iter().any(|c| c == "StoreFile"),
        "{:?}",
        m.commands()
    );
}

#[test]
fn the_three_messages_are_these_bytes() {
    assert_eq!(
        mode_message(),
        hex(
            "FF 00 01 1E 00 00 00 AA 77 23 55 16 00 00 00 0E 00 00 00 47 65 74 4D 61 63 68 69 6E 65 4D 6F 64 65 00 00 00 00"
        )
    );
    let mut exists = hex("FF 00 01 3E 00 00 00 AA 77 23 55 36 00 00 00 09 00 00 00");
    exists.extend(b"FileExist");
    exists.extend(hex("25 00 00 00 04 00 00 00"));
    exists.extend(b"Path");
    exists.extend(hex("19 00 00 00"));
    exists.extend(b"stitchOut\\zigzag_test.exp");
    assert_eq!(design().exists_message(), exists);
    // The design's bytes come after the fields and aren't in their length.
    let mut store = hex("FF 00 01 6E 00 00 00 AA 77 23 55 66 00 00 00 09 00 00 00");
    store.extend(b"StoreFile");
    store.extend(hex("51 00 00 00 04 00 00 00"));
    store.extend(b"Path");
    store.extend(hex("19 00 00 00"));
    store.extend(b"stitchOut\\zigzag_test.exp");
    store.extend(hex("06 00 00 00"));
    store.extend(b"Action");
    store.extend(hex("09 00 00 00"));
    store.extend(b"stitchout");
    store.extend(hex("0A 00 00 00"));
    store.extend(b"DesignInfo");
    store.extend(hex("03 00 00 00"));
    store.extend(b"inf");
    store.extend([1, 2, 3, 4]);
    assert_eq!(design().store_message(), store);
    // No colors, no field for them.
    let bare = Package::new("zigzag_test", vec![1, 2, 3, 4], None).unwrap();
    assert_eq!(bare.store_message().len(), store.len() - 21);
}

#[test]
fn a_design_goes_once_after_both_questions() {
    let m = then(say(hex(ACCEPTED)));
    let mut began = false;
    client(&m)
        .send(&design(), &SendStop::default(), || began = true)
        .unwrap();
    assert!(began);
    stored_once(&m);
    assert_eq!(m.received()[2], design().store_message());
    // One far past the 20,000 bytes the service cuts at goes whole.
    let m = Pretend::b590(&[]);
    let big = Package::new("big", [1, 2].repeat(50_000), None).unwrap();
    client(&m).send(&big, &SendStop::default(), || {}).unwrap();
    assert_eq!(m.received()[2], big.store_message());
}

#[test]
fn asking_the_mode_sends_nothing_else() {
    let m = answers(vec![say(hex(MODE))]);
    let mode = client(&m).mode().unwrap();
    assert_eq!(
        mode,
        Mode {
            name: "Embroidery".into(),
            busy: Some(false)
        }
    );
    assert_eq!(mode.problem(), None);
    assert_eq!(m.commands(), ["GetMachineMode"]);
}

#[test]
fn replies_are_read_by_their_lengths() {
    // A few bytes at a time.
    let bits = |b: Vec<u8>| Act::Say(b.chunks(9).map(<[u8]>::to_vec).collect());
    let m = answers(vec![
        bits(hex(MODE)),
        bits(hex(NOT_THERE)),
        bits(hex(ACCEPTED)),
    ]);
    Client::on_port(m.port())
        .send(&design(), &SendStop::default(), || {})
        .unwrap();
    // Two at once: another message before each, and the next one's answer
    // along with this one's.
    let other = sim::reply("ProgressInfo", &[("Percent", b"5")]);
    let m = answers(vec![
        say([other.clone(), hex(MODE)].concat()),
        say([hex(NOT_THERE), other.clone()].concat()),
        say([other, hex(ACCEPTED)].concat()),
    ]);
    assert_eq!(send(&m), Ok(()));
    stored_once(&m);
}

#[test]
fn nothing_listening_is_the_service_or_the_machine() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    assert_eq!(Client::on_port(port).mode(), Err(Error::NoService));
}

#[test]
fn a_connection_that_says_nothing_is_another_programs() {
    for act in [Act::HangUp, Act::Nothing] {
        let m = answers(vec![act]);
        assert_eq!(send(&m), Err(Error::InUse));
        never_stored(&m);
    }
}

#[test]
fn a_machine_that_isnt_ready_gets_no_design() {
    for (mode, busy, why) in [
        ("Sewing", "false", Error::SewingMode),
        ("Embroidery", "true", Error::Busy),
        ("Update", "false", Error::OtherMode("Update".into())),
        ("Embroidery", "perhaps", Error::BadReply),
    ] {
        let m = answers(vec![say(sim::mode(mode, busy))]);
        assert_eq!(send(&m), Err(why));
        never_stored(&m);
        assert_eq!(m.commands(), ["GetMachineMode"]);
    }
}

#[test]
fn a_design_on_the_machine_is_never_replaced() {
    let m = Pretend::b590(&["stitchOut\\zigzag_test.exp"]);
    assert_eq!(send(&m), Err(Error::NameTaken("zigzag_test".into())));
    never_stored(&m);
    // An answer about another design, or none that says, isn't a no.
    for (name, found) in [
        ("stitchOut/OTHER.EXP", "false"),
        ("stitchOut/ZIGZAG_TEST.EXP", "maybe"),
    ] {
        let r = sim::reply(
            "FileExistResult",
            &[
                ("FileName", name.as_bytes()),
                ("FileFound", found.as_bytes()),
            ],
        );
        let m = answers(vec![say(hex(MODE)), say(r)]);
        assert_eq!(send(&m), Err(Error::BadReply));
        never_stored(&m);
    }
    // One that came to be there since it was asked.
    let m = then(say(sim::status(14)));
    assert_eq!(send(&m), Err(Error::NameTaken("zigzag_test".into())));
    stored_once(&m);
}

#[test]
fn losing_the_machine_before_the_design_is_told_from_after() {
    for (act, why) in [(Act::HangUp, Error::Lost), (Act::Nothing, Error::NoAnswer)] {
        let m = answers(vec![say(hex(MODE)), act]);
        assert_eq!(send(&m), Err(why.clone()));
        assert!(!why.unconfirmed());
        never_stored(&m);
    }
    for (act, why) in [
        (Act::HangUp, Error::LostSending),
        (Act::Nothing, Error::NoReceipt),
        (say(sim::block(b"?")), Error::BadReceipt),
    ] {
        let m = then(act);
        assert_eq!(send(&m), Err(why.clone()));
        assert!(why.unconfirmed(), "it may have arrived");
        stored_once(&m);
    }
}

#[test]
fn a_refusal_keeps_its_code() {
    let m = then(say(hex(REFUSED)));
    let e = send(&m).unwrap_err();
    assert_eq!(e, Error::Refused(Some(25)));
    assert!(
        e.to_string()
            .contains("Open the screen that shows the folders with designs")
    );
    stored_once(&m);
    for code in (1..=24).filter(|c| *c != 14).chain([26, 999, -3]) {
        let e = send(&then(say(sim::status(code)))).unwrap_err();
        assert!(e.to_string().contains(&format!("(code {code})")), "{e}");
    }
    let m = then(say(sim::reply("Status", &[("Result", b"false")])));
    assert_eq!(send(&m), Err(Error::Refused(None)));
    // Refused at a question: the design stays here.
    let m = answers(vec![say(hex(REFUSED))]);
    assert_eq!(send(&m), Err(Error::Refused(Some(25))));
    never_stored(&m);
    assert_eq!((code_name(25), code_name(26)), (Some("not allowed"), None));
}

#[test]
fn replies_that_make_no_sense_stop_it() {
    let changed = |f: &dyn Fn(&mut Vec<u8>)| {
        let mut b = hex(MODE);
        f(&mut b);
        b
    };
    let long = |n: i32| changed(&|b| b[3..7].copy_from_slice(&n.to_le_bytes()));
    for (bytes, why) in [
        (long(MAX_BYTES as i32 + 1), Error::ReplyTooLong),
        (long(-1), Error::BadReply),
        (long(3), Error::BadReply),
        (changed(&|b| b[7] = 0), Error::BadReply),
        // The command's length, a field's, and a name that isn't text.
        (changed(&|b| b[11] = 0x46), Error::BadReply),
        (changed(&|b| b[34] = 0x7F), Error::BadReply),
        (changed(&|b| b[19] = 0xFF), Error::BadReply),
        (changed(&|b| b[1] = 1), Error::ServiceError),
        (changed(&|b| b[2] = 0), Error::SplitReply),
        (sim::reply("MachineMode", &[]), Error::BadReply),
    ] {
        let m = answers(vec![say(bytes)]);
        assert_eq!(send(&m), Err(why));
        never_stored(&m);
    }
    // Cut off in the middle.
    let m = answers(vec![say(hex(MODE)), say(hex(NOT_THERE)[..30].to_vec())]);
    assert_eq!(send(&m), Err(Error::NoAnswer));
}

#[test]
fn stopping_works_until_the_design_goes() {
    let stop = SendStop::default();
    stop.request();
    let m = Pretend::b590(&[]);
    assert_eq!(
        client(&m).send(&design(), &stop, || {}),
        Err(Error::Stopped)
    );
    assert!(m.received().is_empty());
    // Once it's going it's seen through, answer and all.
    let stop = SendStop::default();
    client(&m)
        .send(&design(), &stop, || stop.request())
        .unwrap();
    stored_once(&m);
}

#[test]
fn designs_past_the_limits_arent_sent() {
    let make = |exp: Vec<u8>| Package::new("x", exp, None);
    assert_eq!(make(vec![]), Err(Error::Empty));
    // Only a jump and a cut.
    assert_eq!(
        make(vec![0x80, 4, 1, 1, 0x80, 0x80, 7, 0]),
        Err(Error::Empty)
    );
    assert!(make([1, 1].repeat(MAX_STITCHES)).is_ok());
    assert_eq!(
        make([1, 1].repeat(MAX_STITCHES + 1)),
        Err(Error::TooManyStitches(MAX_STITCHES + 1))
    );
    let colors = |n: usize| {
        [1, 1, 0x80, 1, 0, 0]
            .repeat(n - 1)
            .into_iter()
            .chain([1, 1])
            .collect::<Vec<u8>>()
    };
    assert_eq!(make(colors(MAX_COLORS)).unwrap().colors(), MAX_COLORS);
    assert_eq!(
        make(colors(MAX_COLORS + 1)),
        Err(Error::TooManyColors(MAX_COLORS + 1))
    );
    let jumps = [0x80, 4, 1, 1].repeat(MAX_BYTES / 4);
    assert_eq!(make([vec![1, 1], jumps].concat()), Err(Error::TooLarge));
}

#[test]
fn a_real_design_is_packed_as_zigzag_writes_it() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let badge = path
        .ancestors()
        .map(|p| p.join("examples").join("badge.svg"))
        .find(|p| p.exists())
        .unwrap();
    let doc = crate::document::Document::open(&badge).unwrap();
    let d = doc.plan();
    let exp = crate::formats::write_format_with(&d, "exp", &doc.settings.export_options()).unwrap();
    let mut files = vec![("exp", exp.clone())];
    files.extend(crate::formats::companions(&d, "exp"));
    let p = Package::from_files("Rosé badge", files).unwrap();
    assert_eq!(
        (p.name(), p.path().as_str()),
        ("Rose-badge", "stitchOut\\Rose-badge.exp")
    );
    assert_eq!(p.colors(), d.blocks.len());
    assert!(p.stitches() >= d.stitch_count(), "locks are stitches too");
    let m = p.store_message();
    assert!(m.ends_with(&exp));
    let inf = crate::formats::more::write_inf(&d);
    assert!(m.windows(inf.len()).any(|w| w == inf));
}

#[test]
fn names_are_spelled_in_plain_letters() {
    assert_eq!(machine_name("Blå_rose"), "Blaa_rose");
    assert_eq!(machine_name("Rødgrød æble (2)"), "Roedgroed-aeble-2");
    assert_eq!(machine_name("e\u{301}te\u{301}"), "ete");
    assert_eq!(machine_name("花"), "design");
    assert_eq!(machine_name(&"å".repeat(20)).len(), 24);
}

#[test]
fn other_names_to_offer_fit_the_machine() {
    assert_eq!(next_name("badge"), "badge-2");
    assert_eq!(next_name("badge-2"), "badge-3");
    assert_eq!(next_name("badge-9"), "badge-10");
    assert_eq!(next_name("logo-2026-a"), "logo-2026-a-2");
    assert_eq!(next_name(&"a".repeat(24)), format!("{}-2", "a".repeat(22)));
    assert_eq!(next_name("-7"), "-7-2");
}

#[test]
fn every_message_says_something_and_fills_in() {
    let all = Error::messages();
    assert!(all.contains(&refusal(25)));
    let filled = [
        Error::Unreachable("no way".into()),
        Error::OtherMode("Update".into()),
        Error::NameTaken("badge".into()),
        Error::TooManyStitches(130_000),
        Error::TooManyColors(200),
        Error::Refused(Some(13)),
    ];
    for e in filled {
        assert!(all.contains(&e.template()));
        assert!(!e.to_string().contains('{'), "{e}");
    }
}

//! Sending to a BERNINA from the window, to a pretend machine.

use super::tests::studio;
use super::*;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use zigzag::machine::bernina::sim::{self, Act, Pretend};

fn bernina(m: &Pretend) -> Harness<'static, Studio> {
    let (mut h, _) = studio("bernina-b590");
    let wait = Duration::from_millis(500);
    h.state_mut().wlan.bernina = bernina::Client::on_port(m.port()).waiting(wait, wait);
    h.state_mut().send_action();
    h.run_steps(3);
    h
}

/// Click Send and wait for how it went.
fn send(h: &mut Harness<'_, Studio>) -> Sent {
    h.get_by_label("Send Design").click();
    for _ in 0..1500 {
        h.run_steps(1);
        if let Some(sent) = h.state().wlan.snapshot().sent {
            h.run_steps(3);
            return sent;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    panic!("never sent");
}

#[test]
fn send_opens_the_window_and_the_design_goes_to_the_machine() {
    let m = Pretend::b590(&[]);
    let mut h = bernina(&m);
    assert!(h.state().wlan.open && h.state().sends_bernina());
    assert!(h.query_all_by_label("BERNINA B 590").next().is_some());
    assert!(
        h.query_by_label_contains("Connected").is_none(),
        "nobody asked it"
    );
    assert!(h.query_by_label("Refresh").is_none());
    assert!(m.received().is_empty(), "nor does opening the window");
    let sent = send(&mut h);
    assert_eq!(sent.result, Ok(Some("badge.exp".into())));
    assert_eq!(m.commands(), ["GetMachineMode", "FileExist", "StoreFile"]);
    assert_eq!(sim::path_of(&m.received()[2]), "stitchOut\\badge.exp");
    let d = &h.state().ed.design;
    let exp =
        zigzag::formats::write_format_with(d, "exp", &h.state().ed.doc.settings.export_options())
            .unwrap();
    assert!(m.received()[2].ends_with(&exp));
    assert!(h.query_by_label_contains("Sent to BERNINA B 590").is_some());
}

#[test]
fn a_taken_name_offers_another_to_send_by() {
    let m = Pretend::b590(&["stitchOut\\badge.exp"]);
    let mut h = bernina(&m);
    assert!(send(&mut h).result.is_err());
    assert!(
        h.query_by_label_contains("already a design called badge")
            .is_some()
    );
    assert!(!m.commands().contains(&"StoreFile".to_string()));
    assert!(h.query_by_label("Name on the machine").is_some());
    assert_eq!(h.state().wlan.bernina_name("badge"), "badge-2");
    assert_eq!(
        h.state().wlan.bernina_name("other"),
        "other",
        "only that design"
    );
    assert_eq!(send(&mut h).result, Ok(Some("badge-2.exp".into())));
}

#[test]
fn why_it_didnt_go_is_shown_and_told_to_agents_in_english() {
    let m = Pretend::new(|_, _| Act::Say(vec![sim::mode("Sewing", "false")]));
    let mut h = bernina(&m);
    let sent = send(&mut h);
    assert_eq!(sent.result, Err(bernina::Error::SewingMode.to_string()));
    assert!(
        h.query_by_label_contains("The machine is set to sewing")
            .is_some()
    );
    let mut s = h.state().wlan.snapshot();
    s.sent.as_mut().unwrap().result = Err("Maskinen er indstillet til syning.".into());
    *h.state().wlan.shared.lock().unwrap() = s;
    let last = h.state().wlan_json()["last_send"].clone();
    assert_eq!(last["error"], bernina::Error::SewingMode.to_string());
}

#[test]
fn agents_send_by_another_name() {
    let m = Pretend::b590(&[]);
    let mut h = bernina(&m);
    let r = h.state_mut().run_tool(
        "send_to_machine",
        &serde_json::json!({ "name": "Åse 1.exp" }),
    );
    assert!(!r.is_error);
    for _ in 0..1500 {
        if h.state().wlan.snapshot().sent.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(
        h.state().wlan_json()["last_send"]["stored_as"],
        "Aase-1.exp"
    );
}

#[test]
fn a_saved_design_goes_by_itself() {
    let m = Pretend::b590(&[]);
    let mut h = bernina(&m);
    h.state_mut().toggle_wlan_window();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let files: Vec<_> = crate::browse::list(&dir)
        .unwrap()
        .into_iter()
        .filter(|f| f.name == "badge.svg" || f.name == "mosaic.svg")
        .collect();
    assert_eq!(files.len(), 2);
    h.state_mut().open_file_send(files.clone());
    h.run_steps(3);
    assert!(h.query_by_label_contains("one design at a time").is_some());
    let ctx = egui::Context::default();
    assert!(h.state_mut().start_queue(&ctx, Dest::Bernina).is_err());
    h.state_mut().close_file_send();
    h.state_mut().open_file_send(
        files
            .into_iter()
            .filter(|f| f.name == "badge.svg")
            .collect(),
    );
    h.run_steps(3);
    assert_eq!(send(&mut h).result, Ok(Some("badge.exp".into())));
    assert_eq!(m.commands(), ["GetMachineMode", "FileExist", "StoreFile"]);
}

#[test]
fn only_windows_offers_it() {
    let works = crate::machines::link_works;
    assert!(works("bernina-usb", true) && !works("bernina-usb", false));
    assert!(works("brother-usb", false));
}

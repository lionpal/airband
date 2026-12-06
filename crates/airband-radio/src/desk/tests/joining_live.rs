//! A new client added from one he already has, through a real relay and real towers of this build:
//! tools/e2e-join.py starts them, pairs a phone with each, and runs this with what it made in AIRBAND_E2E_JOIN. Here
//! the phone's core scans the code a PC's core shows; the code is compared on the PC and Add said on the phone; each
//! tower makes the PC a pairing and seals it to the PC's one-time key; the PC reaches both towers with what it kept;
//! the phone lists it among his clients and disconnects it. Skipped (passes at once) when it is not given.
use super::*;
use airband_core::join::Role;

/// What the suite made: the relay, the phone's links (one per tower) and the towers' names.
#[derive(serde::Deserialize)]
struct Given {
    links: Vec<String>,
    towers: Vec<String>,
}

fn temp(what: &str) -> String {
    let dir = std::env::temp_dir().join(format!("airband-join-live-{what}-{}", random_hex(4)));
    std::fs::create_dir_all(&dir).unwrap();
    dir.to_string_lossy().into_owned()
}

fn until<T>(what: &str, seconds: u64, ready: impl Fn() -> Option<T>) -> T {
    let end = std::time::Instant::now() + Duration::from_secs(seconds);
    while std::time::Instant::now() < end {
        if let Some(t) = ready() {
            return t;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("never came: {what}");
}

/// Wait for this stage; a failure is said in its own words rather than as a wait that ran out.
fn stage(desk: &Desk, want: JoinStage) -> JoinView {
    let v = until(&format!("{want:?}"), 60, || desk.join_view().filter(|v| v.stage == want || v.stage == JoinStage::Failed));
    assert!(v.stage == want, "{:?} instead of {want:?}: {} {}", v.stage, v.title, v.body);
    v
}

#[test]
#[ignore = "run by tools/e2e-join.py with a relay and towers of this build"]
fn a_pc_is_added_through_a_real_relay_to_every_tower_and_disconnected_again() {
    let Ok(file) = std::env::var("AIRBAND_E2E_JOIN") else { return };
    let given: Given = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let host = || Arc::new(Watching(std::sync::atomic::AtomicBool::new(true)));
    // nothing kept yet on either: as on a device just set up
    let phone = Desk::open(temp("phone"), host());
    phone.links_read(KeptLinks::Nothing);
    for link in &given.links {
        assert_eq!(phone.pair(link.clone()).told, None);
    }
    let mut towers = given.towers.clone();
    towers.sort();
    // a tower serves a new pairing through the relay a few seconds after it is made: his phone reaches both first
    let reaches = |desk: &Desk| desk.clients().rows.into_iter().find(|r| r.you && towers.iter().all(|t| r.computers.contains(t.as_str())));
    until("the phone reaching every tower", 60, || reaches(&phone));
    let pc = Desk::open(temp("pc"), host());
    pc.links_read(KeptLinks::Nothing);

    // the PC shows its code; his phone scans it and asks him
    pc.join_show(Role::Joiner);
    let code = pc.shared.joining.lock().unwrap().as_ref().unwrap().code_link();
    let asked = phone.join_scan(code);
    assert_eq!(asked.stage, JoinStage::Asking, "{} {}", asked.title, asked.body);
    let matches = stage(&pc, JoinStage::Asking);
    assert_eq!(matches.code, asked.code, "the same check code on both");
    phone.join_yes();
    pc.join_yes();

    // the towers' pairings come to the PC, sealed to it, and are kept
    let came = until("pairings for the PC", 60, || pc.join_view().filter(|v| v.keep || v.stage == JoinStage::Failed));
    assert!(came.keep, "{} {}", came.title, came.body);
    let kept = pc.join_keep().keep.expect("links to keep");
    let mut names: Vec<String> = kept.iter().map(|l| airband_core::pairing::Pairing::computer(l).unwrap()).collect();
    names.sort();
    assert_eq!(names, towers);
    stage(&phone, JoinStage::Done);
    stage(&pc, JoinStage::Done);

    // the PC reaches every tower with its own pairing, and the phone lists it as one client of all of them
    let mine = until("the PC reaching every tower", 60, || reaches(&pc));
    // the PC lists itself as "<name> (this ...)", the phone as "<name>"
    let theirs = |r: &ClientRow| !r.you && mine.name.starts_with(&format!("{} (", r.name));
    let row = until("the PC in the phone's list", 30, || phone.clients().rows.into_iter().find(theirs));
    assert!(row.disconnect.as_ref().is_some_and(|d| d.owner));
    let said = phone.disconnect_client(row.id.clone());
    assert!(said.contains("disconnected"), "{said}");
    until("the PC gone from the phone's list", 30, || (!phone.clients().rows.iter().any(theirs)).then_some(()));
    pc.stop();
    phone.stop();
}

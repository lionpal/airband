//! The phone's own files: one that could not be read is told once, and the team colours file holds only teams
//! that are still there.
use super::*;

struct Noted(Mutex<Vec<String>>);
impl DeskHost for Noted {
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) -> Option<String> { None }
    fn record_start(&self, _: u32) -> bool {
        false
    }
    fn record_read(&self) -> Vec<u8> {
        Vec::new()
    }
    fn record_stop(&self) {}
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, text: String, _: NoteLevel) {
        self.0.lock().unwrap().push(text);
    }
    fn hearing(&self, _: String) {}
    fn words(&self, _: String, _: Vec<u32>, _: Vec<u32>) {}
    fn watching(&self) -> bool {
        true
    }
    fn device(&self) -> HostDevice {
        HostDevice::default()
    }
    fn run_model(&self, _: String, _: String, _: ChoiceJob, _: Vec<u8>) -> Option<Vec<u8>> {
        None
    }
}

#[test]
fn a_file_of_his_that_could_not_be_read_is_told_once_as_the_app_opens() {
    let dir = temp_dir("damaged");
    for file in ["read.json", "colours.json", "choices.json"] {
        std::fs::write(dir.join(file), b"{ half written").unwrap();
    }
    let host = Arc::new(Noted(Mutex::new(Vec::new())));
    let _desk = Desk::open(dir.display().to_string(), host.clone());
    let notes = host.0.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&dir);
    // each set aside, and said so once
    let set_aside = |what| crate::kept::damaged(&airband_io::kept::Loaded::SetAside { why: String::new() }, what).unwrap().told(crate::engines::DeviceKind::Phone);
    let mut told = notes.clone();
    told.sort();
    let mut expected = vec![set_aside(crate::desk::view::READ_WHAT), set_aside(crate::desk::colours::COLOURS_WHAT), set_aside(crate::choices::CHOICES_WHAT)];
    expected.sort();
    assert_eq!(told, expected);
}

#[test]
fn a_file_of_his_a_newer_build_kept_is_told_and_left_exactly_as_it_is() {
    let dir = temp_dir("newer");
    let files = ["read.json", "colours.json", "choices.json", "intents.json", "demo.json"];
    let newer = |file: &str| format!(r#"{{"schema":"airband.kept.{}/9","shape":"new"}}"#, file.trim_end_matches(".json"));
    for file in files {
        std::fs::write(dir.join(file), newer(file)).unwrap();
    }
    let host = Arc::new(Noted(Mutex::new(Vec::new())));
    let desk = Desk::open(dir.display().to_string(), host.clone());
    // a change to each is refused, never written over what the newer build kept
    desk.open_demo();
    let notes = host.0.lock().unwrap().clone();
    let left: Vec<String> = files.iter().map(|f| std::fs::read_to_string(dir.join(f)).unwrap()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    let newer_kept = |what| crate::kept::damaged(&airband_io::kept::Loaded::Newer { version: 9, why: String::new() }, what).unwrap().told(crate::engines::DeviceKind::Phone);
    let whats = [crate::desk::view::READ_WHAT, crate::desk::colours::COLOURS_WHAT, crate::choices::CHOICES_WHAT, crate::desk::intents::INTENTS_WHAT, crate::desk::demo::DEMO_WHAT];
    assert!(whats.iter().all(|what| notes.contains(&newer_kept(what))), "{notes:?}");
    for (file, left) in files.iter().zip(left) {
        assert_eq!(left, newer(file), "{file}");
    }
}

#[test]
fn files_that_read_tell_him_nothing() {
    let dir = temp_dir("fine");
    let host = Arc::new(Noted(Mutex::new(Vec::new())));
    let _desk = Desk::open(dir.display().to_string(), host.clone());
    let notes = host.0.lock().unwrap().clone();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_colour_kept_for_a_team_no_computer_has_is_let_go_and_the_rest_stay() {
    let dir = temp_dir("colours-prune");
    let mut colours = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    let _ = colours.see(["mini/shop".to_string(), "mini/garden".to_string(), "laptop/shop".to_string()]).map(|s| s.write(crate::engines::DeviceKind::Phone));
    let still: std::collections::BTreeSet<String> = ["mini/shop".to_string(), "laptop/shop".to_string()].into();
    let lost = colours.keep_only(&still).and_then(|s| s.write(crate::engines::DeviceKind::Phone));
    assert!(lost.is_none());
    let again = super::super::colours::Colours::open(dir.to_str().unwrap(), 6);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(again.of("mini/garden"), None, "a gone team keeps its colour on disk");
    assert_eq!((again.of("mini/shop"), again.of("laptop/shop")), (colours.of("mini/shop"), colours.of("laptop/shop")));
}

/// Every picture, written and read back, is itself, alone and kept for a computer in `read.json`; and only the
/// nine older builds know are kept where they read it. (`computer_pictures()` is checked to list every one.)
#[test]
fn every_computer_picture_reads_back_as_itself() {
    let every: Vec<ComputerPicture> = crate::desk::computer_pictures().into_iter().map(|p| p.picture).collect();
    assert_eq!(every.len(), 51);
    for picture in every {
        let text = serde_json::to_string(&picture).unwrap();
        assert_eq!(serde_json::from_str::<ComputerPicture>(&text).unwrap(), picture, "{text}");
        let mut marks = Marks::default();
        marks.set_picture("c1".into(), picture);
        let text = serde_json::to_string(&marks).unwrap();
        let back: Marks = serde_json::from_str(&text).unwrap();
        assert_eq!(back.picture("c1"), Some(picture), "{text}");
        let older: OlderMarks = serde_json::from_str(&text).expect("an older build reads it");
        assert_eq!(matches!(older.pictures.get("c1"), Some(OlderPicture::Plain)), !picture.read_by_older() || picture == ComputerPicture::Plain, "{text}");
    }
}

/// A picture from a newer build reads as a plain computer, and the rest of `read.json` with it.
#[test]
fn a_computer_picture_this_build_does_not_know_reads_as_plain() {
    assert_eq!(serde_json::from_str::<ComputerPicture>(r#""spaceship""#).unwrap(), ComputerPicture::Plain);
    let marks: Marks = serde_json::from_str(r#"{"since":1,"upto":{"a":2},"pictures":{"c1":"spaceship","c2":"laptop"}}"#).unwrap();
    assert_eq!(marks.upto.get("a"), Some(&2));
    assert_eq!(marks.picture("c1"), Some(ComputerPicture::Plain));
    assert_eq!(marks.picture("c2"), Some(ComputerPicture::Laptop));
}

/// What a build from before the fun pictures reads `read.json` as: every field it has, the same, and its
/// pictures only of the nine it knows.
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum OlderPicture {
    Laptop,
    Mini,
    Studio,
    Imac,
    Pro,
    Plain,
    Pc,
    Server,
    Chip,
}
#[derive(serde::Deserialize)]
struct OlderMarks {
    #[allow(dead_code)]
    since: u64,
    #[allow(dead_code)]
    upto: HashMap<String, u64>,
    #[serde(default)]
    pictures: BTreeMap<String, OlderPicture>,
}

/// A fun picture is kept so the app put back to a build from before them still reads the file, and draws that
/// computer plain; this build reads it as he picked it, and a pick an older build knows clears it.
#[test]
fn a_new_computer_picture_leaves_read_json_readable_by_an_older_build() {
    let mut marks = Marks::default();
    marks.set_picture("c1".into(), ComputerPicture::Cat);
    marks.set_picture("c2".into(), ComputerPicture::Tower);
    marks.set_picture("c3".into(), ComputerPicture::Server);
    let text = serde_json::to_string(&marks).unwrap();
    let older: OlderMarks = serde_json::from_str(&text).expect("an older build reads it");
    assert!(matches!(older.pictures.get("c1"), Some(OlderPicture::Plain)));
    assert!(matches!(older.pictures.get("c2"), Some(OlderPicture::Plain)));
    assert!(matches!(older.pictures.get("c3"), Some(OlderPicture::Server)));
    let back: Marks = serde_json::from_str(&text).unwrap();
    assert_eq!([back.picture("c1"), back.picture("c2"), back.picture("c3")], [Some(ComputerPicture::Cat), Some(ComputerPicture::Tower), Some(ComputerPicture::Server)]);
    // back to a picture every build knows: nothing is left over it
    marks.set_picture("c1".into(), ComputerPicture::Laptop);
    assert_eq!(marks.picture("c1"), Some(ComputerPicture::Laptop));
    assert!(!serde_json::to_string(&marks).unwrap().contains("cat"));
    // with no fun pictures the file is as an older build wrote it
    assert!(!serde_json::to_string(&Marks::default()).unwrap().contains("newer_pictures"));
}

/// A pick made while the file was being saved is kept over the file's, whichever kind each is.
#[test]
fn a_computer_picture_picked_since_is_kept_over_the_files() {
    use crate::kept::Rejoin;
    let mut file = Marks::default();
    file.set_picture("c1".into(), ComputerPicture::Cat);
    file.set_picture("c2".into(), ComputerPicture::Laptop);
    let mut since = Marks::default();
    since.set_picture("c1".into(), ComputerPicture::Mini);
    since.set_picture("c2".into(), ComputerPicture::Alien);
    file.rejoin(since);
    assert_eq!([file.picture("c1"), file.picture("c2")], [Some(ComputerPicture::Mini), Some(ComputerPicture::Alien)]);
}

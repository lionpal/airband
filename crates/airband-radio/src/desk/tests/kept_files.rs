//! The phone's own files: one that could not be read is told once, and the team colours file holds only teams
//! that are still there.
use super::*;

struct Noted(Mutex<Vec<String>>);
impl DeskHost for Noted {
    fn vault(&self) -> Arc<dyn crate::Vault> {
        Arc::new(crate::vault::Memory::default())
    }
    fn play(&self, _: u32, _: Vec<u8>, _: bool) {}
    fn record_start(&self, _: u32) -> bool {
        false
    }
    fn record_read(&self) -> Vec<u8> {
        Vec::new()
    }
    fn record_stop(&self) {}
    fn changed(&self) {}
    fn status(&self, _: RadioStatus) {}
    fn note(&self, text: String) {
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

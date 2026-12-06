//! What a desktop app's Settings and first run say ([`super::super::settings_words`]).
use super::*;

#[test]
fn settings_asks_before_a_change_and_says_when_it_downloads_first() {
    let asked = choice_question(ChoiceJob::Ears, "Whisper".into(), Some(65));
    assert_eq!((asked.title.as_str(), asked.button.as_str()), ("Download Whisper (65\u{a0}MB) and listen with it?", "Download"));
    let asked = choice_question(ChoiceJob::Voice, "Kokoro".into(), None);
    assert_eq!((asked.title.as_str(), asked.button.as_str()), ("Speak with Kokoro here?", "Switch"));
    // what writes his summaries is never downloaded here: it runs on his computer or at a service
    assert_eq!(choice_question(ChoiceJob::Reads, "Claude".into(), Some(10)).title, "Have Claude write your summaries?");
}

#[test]
fn each_job_has_its_own_page_title_and_every_picture_is_offered_once() {
    let titles: Vec<String> = [ChoiceJob::Reads, ChoiceJob::Ears, ChoiceJob::Voice].into_iter().map(|j| job_words(j).title).collect();
    assert_eq!(titles, ["Summaries", "Listening", "Voice"]);
    let pictures = computer_pictures();
    use ComputerPicture::*;
    // every one, matched by name so a picture added to the enum and not here fails to compile
    let every = |p: ComputerPicture| match p {
        Laptop | Mini | Studio | Imac | Pro | Pc | Server | Chip | Tower | Plain => false,
        Cat | Dog | Fox | Rabbit | Panda | Owl | Frog | Fish | Octopus | Paw | Alien | Ghost | Robot | Skull | Smiley | Rocket | Ufo | Planet | Moon
        | Sun | Star | Cloud | Rainbow | Bolt | Flame | Leaf | Tree | Flower | Mushroom | Cactus | Pizza | Coffee | Donut | Crown | Gem
        | Heart | Music | Headphones | Game | Dice | Anchor => true,
    };
    assert_eq!(pictures.len(), 51, "every picture a computer can have");
    assert_eq!(pictures.iter().filter(|p| p.fun).count(), 41, "the fun ones");
    assert_eq!(pictures[0].picture, ComputerPicture::Laptop, "in the picker's order");
    for p in &pictures {
        assert_eq!(p.fun, every(p.picture), "{p:?} in its group");
    }
    // the computers first, then the fun ones
    assert!(pictures.windows(2).all(|w| w[0].fun <= w[1].fun));
    for p in &pictures {
        assert_eq!(pictures.iter().filter(|q| q.picture == p.picture).count(), 1, "{p:?} once");
        assert!(!p.name.is_empty());
    }
}

#[test]
fn an_allowance_is_drawn_as_nearly_gone_only_near_its_end() {
    assert_eq!(limit_level(0.2), LimitLevel::Room);
    assert_eq!(limit_level(0.75), LimitLevel::Most);
    assert_eq!(limit_level(0.89), LimitLevel::Most);
    assert_eq!(limit_level(0.9), LimitLevel::NearlyAll);
    assert_eq!(limit_level(1.0), LimitLevel::NearlyAll);
}

#[test]
fn each_way_to_a_computer_is_read_out_with_how_it_stands() {
    assert_eq!(way_words(DeskWay::Relay, DeskPath::Working, true), "Through the relay: working, in use");
    assert_eq!(way_words(DeskWay::Near, DeskPath::Failed { why: "Your computer did not answer in time.".into() }, false), "On this network: not working. Your computer did not answer in time.");
    assert_eq!(way_words(DeskWay::Near, DeskPath::Off, false), "On this network: off");
}

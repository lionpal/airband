//! What he picked, as it is kept in `choices.json`.
use super::*;
use crate::desk::Intent;

/// What he picked for a job done on this device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Pick {
    pub(super) place: ChoicePlace,
    /// The model's kind or the provider's id.
    #[serde(default)]
    pub(super) id: String,
    /// For a service: which of its provider's offers.
    #[serde(default)]
    pub(super) offer: String,
    /// What a service was told beyond its key.
    #[serde(default)]
    pub(super) set: BTreeMap<String, String>,
    /// Which of a model's voices speaks. Empty is its usual one.
    #[serde(default)]
    pub(super) voice: String,
}

/// Why a computer was not sent what writes his summaries: it needs a key, and neither it nor this phone has one.
pub(crate) const NO_KEY: &str = "It has no key for this. Add one here.";

/// Why a computer was not sent something, decided here: it could not take it as things are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Withheld {
    /// It needs a key that neither it nor this phone has.
    NoKey,
}

impl Withheld {
    /// In words for him.
    pub(crate) fn said(self) -> String {
        match self {
            Withheld::NoKey => NO_KEY.into(),
        }
    }
}

/// What is to write his summaries, sent to every computer ([`Intent`]): it waits for each that has not
/// answered, and is let go once every computer has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReadsWanted {
    /// The provider's id, and which of its offers.
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) offer: String,
    #[serde(default)]
    pub(crate) set: BTreeMap<String, String>,
    /// He picked it himself. Otherwise it follows from the coding tool he said he uses most, and changes when
    /// that does.
    #[serde(default)]
    pub(crate) his: bool,
}

impl ReadsWanted {
    /// What one computer is sent: with no key when it keeps its own or the provider takes none; else with the
    /// key on this phone. Err, in words for him, when it needs a key neither has. `there` is what that
    /// computer says it can read with.
    pub(crate) fn body_for(&self, phone_key: Option<&str>, there: &ReadsOffered) -> Result<airband_core::radio::SetReads, Withheld> {
        let offer = there.offers.iter().find(|r| r.provider == self.id && r.offer == self.offer);
        let needs_key = offer.map_or_else(|| airband_core::providers::provider(&self.id).is_some_and(|p| p.key), |r| r.key);
        // a computer's own key is its own: the phone's goes only where there is none
        let key = match phone_key.filter(|k| !k.is_empty()) {
            _ if !needs_key || offer.is_some_and(|r| r.has_key) => String::new(),
            Some(key) => key.to_string(),
            None => return Err(Withheld::NoKey),
        };
        Ok(airband_core::radio::SetReads { kind: self.id.clone(), offer: self.offer.clone(), key, set: self.set.clone() })
    }
}

/// Everything kept about what he chose: `choices.json` (`airband.kept.choices/1`; version 0, from before versions,
/// has the same shape).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Saved {
    #[serde(default)]
    pub(super) ears: Option<Pick>,
    #[serde(default)]
    pub(super) voice: Option<Pick>,
    /// What hears him while the listening model he chose is not ready yet: a service with a key of his. Never
    /// the same as `ears`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) ears_backup: Option<Pick>,
    #[serde(default)]
    pub(super) reads: Option<Intent<ReadsWanted>>,
    /// The coding tools he uses, by id, in the order he added them. The order decides nothing.
    #[serde(default)]
    pub(super) tools: Vec<String>,
    /// The coding tool whose sign-in writes his summaries while no computer has said what it reads with, by
    /// id: the one he picked, or the only one of his that can. Nothing while he has not said among several.
    #[serde(default)]
    pub(super) summary_tool: Option<String>,
    /// What his computer last said can read for it, and which does. Nothing until a computer has said.
    #[serde(default)]
    pub(super) offered: Option<ReadsOffered>,
    /// The providers each computer keeps a summary key of its own for, by the computer's id, as each last
    /// said. The phone asks him for a key only when some paired computer has none of its own.
    #[serde(default)]
    pub(super) kept_there: BTreeMap<StationId, Vec<String>>,
    /// What was changed while the file could not be read, to be kept over what it holds once it can be.
    #[serde(skip)]
    pub(super) touched: Touched,
}

impl airband_core::schema::Versioned for Saved {
    const SPEAKS: airband_core::schema::Speaks = airband_core::schema::Speaks { name: "airband.kept.choices", oldest: 0, newest: 1 };
}
impl airband_io::kept::Keepable for Saved {}

/// Which parts of [`Saved`] were changed since the app opened. Not part of what is kept: two that differ only
/// in this are the same.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Touched {
    ears: bool,
    voice: bool,
    ears_backup: bool,
    reads: bool,
    tools: bool,
    offered: bool,
    kept_there: bool,
}

impl PartialEq for Touched {
    fn eq(&self, _: &Touched) -> bool {
        true
    }
}

impl Touched {
    /// What differs between `before` and `after`, added to what had.
    pub(super) fn add(&mut self, before: &Saved, after: &Saved) {
        self.ears |= before.ears != after.ears;
        self.voice |= before.voice != after.voice;
        self.ears_backup |= before.ears_backup != after.ears_backup;
        self.reads |= before.reads != after.reads;
        self.tools |= before.tools != after.tools || before.summary_tool != after.summary_tool;
        self.offered |= before.offered != after.offered;
        self.kept_there |= before.kept_there != after.kept_there;
    }
}

impl crate::kept::Rejoin for Saved {
    /// What he chose while the file could not be read is kept over what it holds; the rest is the file's.
    fn rejoin(&mut self, since: Saved) {
        let t = since.touched;
        if t.ears {
            self.ears = since.ears;
        }
        if t.voice {
            self.voice = since.voice;
        }
        if t.ears_backup {
            self.ears_backup = since.ears_backup;
        }
        if t.reads {
            self.reads = since.reads;
        }
        if t.tools {
            self.tools = since.tools;
            self.summary_tool = since.summary_tool;
        }
        if t.offered {
            self.offered = since.offered;
        }
        if t.kept_there {
            self.kept_there.extend(since.kept_there);
        }
    }
}

impl Saved {
    /// A new install: for listening and for the voice, the model whose row says it is the usual one
    /// (`usual` in its row) and that runs on this device, because it needs nothing from him (it is fetched when
    /// he finishes the first run). Where no row says so for a job, nothing is chosen for it. Which coding
    /// tools he uses is his to say: none is taken for his until he picks.
    pub(super) fn fresh(device: &HostDevice) -> Saved {
        let usual = |job: Job| crate::models::usual(device, job).map(|m| Pick { place: ChoicePlace::Phone, id: m.kind.clone(), offer: String::new(), set: BTreeMap::new(), voice: String::new() });
        Saved { ears: usual(Job::Ears), voice: usual(Job::Voice), ..Saved::default() }
    }

    /// Is a key for `provider` wanted from him: some paired computer has said it keeps none of its own. One
    /// that has not said yet is not taken to have none.
    pub(super) fn key_wanted(&self, paired: &[StationId], provider: &str) -> bool {
        paired.iter().any(|c| self.kept_there.get(c).is_some_and(|p| !p.iter().any(|p| p == provider)))
    }

    /// What a computer said it can read with: which providers it keeps a key of its own for.
    pub(super) fn heard_from(&mut self, computer: &StationId, offered: &ReadsOffered) {
        self.kept_there.insert(computer.clone(), offered.offers.iter().filter(|o| o.has_key).map(|o| o.provider.clone()).collect());
    }

    /// What is chosen on this device for a job, if anything is.
    pub(super) fn pick(&self, job: ChoiceJob) -> Option<Pick> {
        match job {
            ChoiceJob::Ears => self.ears.clone(),
            ChoiceJob::Voice => self.voice.clone(),
            ChoiceJob::Reads => None,
        }
    }

    /// His backup for listening, while it is something other than what he chose to listen with.
    pub(super) fn backup(&self) -> Option<Pick> {
        self.ears_backup.clone().filter(|b| self.ears.as_ref().is_none_or(|e| !(e.place == b.place && e.id == b.id && e.offer == b.offer)))
    }

    /// The coding tools he uses are these. The one whose sign-in writes his summaries stays while he still uses
    /// it; otherwise it is the only one of his that can, and with several he is asked
    /// ([`Saved::summary_tool_wanted`]). Nothing is taken for his by the order of the list.
    pub(super) fn use_tools(&mut self, tools: Vec<String>) {
        self.tools = tools;
        let can = self.summary_tools();
        if self.summary_tool.as_ref().is_none_or(|t| !can.contains(t)) {
            self.summary_tool = match can.as_slice() {
                [only] => Some(only.clone()),
                _ => None,
            };
        }
        self.follow_summary_tool();
    }

    /// He picked the coding tool whose sign-in writes his summaries. False when it is not one of his that can.
    pub(super) fn summaries_by(&mut self, tool: String) -> bool {
        if !self.summary_tools().contains(&tool) {
            return false;
        }
        self.summary_tool = Some(tool);
        self.follow_summary_tool();
        true
    }

    /// His coding tools whose sign-in can write summaries, by id.
    pub(super) fn summary_tools(&self) -> Vec<String> {
        self.tools.iter().filter(|t| tool_reads(t).is_some()).cloned().collect()
    }

    /// He is to say whose sign-in writes his summaries: several of his tools can, he has picked none, and
    /// nothing else decides it (no computer has said, he did not pick a service himself).
    pub(super) fn summary_tool_wanted(&self) -> bool {
        self.follows_tool() && self.summary_tool.is_none() && self.summary_tools().len() > 1
    }

    /// While no computer has said what it reads with and he has not picked for himself, what waits to write his
    /// summaries follows the coding tool's sign-in.
    fn follows_tool(&self) -> bool {
        self.offered.is_none() && self.reads.as_ref().is_none_or(|w| !w.wanted.his)
    }

    /// What waits to write his summaries, from the coding tool chosen for them: its sign-in, or nothing.
    fn follow_summary_tool(&mut self) {
        if self.follows_tool() {
            let before = self.reads.take();
            self.reads = self.summary_tool.as_deref().and_then(tool_reads).map(|s| Intent::after(before.as_ref(), ReadsWanted { id: s.kind, offer: s.offer, set: BTreeMap::new(), his: false }));
        }
    }
}

/// The offer a coding tool's sign-in writes summaries with: the one its row marks as the one to use for it (the
/// catalogue has one at most: its checks refuse a second). None marked is none.
fn tool_reads(tool: &str) -> Option<crate::services::Service> {
    crate::services::services(Job::Summary).into_iter().find(|s| !tool.is_empty() && s.login == tool && !s.more)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::Rejoin;

    fn offered(has_key: bool) -> ReadsOffered {
        ReadsOffered { offers: vec![airband_core::radio::ReadsOffer { provider: "fixture-reader".into(), offer: "fixture-offer".into(), key: true, has_key, ..Default::default() }], ..ReadsOffered::default() }
    }

    #[test]
    fn a_summary_key_is_asked_for_only_when_a_paired_computer_has_said_it_has_none() {
        let (main, other, gone) = (StationId::new("main"), StationId::new("other"), StationId::new("gone"));
        let mut s = Saved::default();
        s.heard_from(&main, &offered(true));
        assert!(!s.key_wanted(&[main.clone(), other.clone()], "fixture-reader"), "one not heard from yet is not taken to have none");
        s.heard_from(&other, &offered(false));
        assert!(s.key_wanted(&[main.clone(), other.clone()], "fixture-reader"));
        s.heard_from(&gone, &offered(false));
        assert!(!s.key_wanted(std::slice::from_ref(&main), "fixture-reader"), "a computer since unpaired counts for nothing");
    }

    #[test]
    fn what_he_chose_while_the_file_could_not_be_read_is_kept_over_what_it_holds() {
        let pick = |id: &str| Pick { place: ChoicePlace::Phone, id: id.into(), offer: String::new(), set: BTreeMap::new(), voice: String::new() };
        let mut found = Saved { ears: Some(pick("kept-ears")), voice: Some(pick("kept-voice")), tools: vec!["some-tool".into()], ..Saved::default() };
        let before = Saved { ears: Some(pick("usual")), voice: Some(pick("usual")), ..Saved::default() };
        let mut since = Saved { voice: Some(pick("chosen-since")), ..before.clone() };
        let mut touched = Touched::default();
        touched.add(&before, &since);
        since.touched = touched;
        found.rejoin(since);
        assert_eq!(found.ears, Some(pick("kept-ears")), "a usual one put in at open replaced what he had chosen");
        assert_eq!(found.voice, Some(pick("chosen-since")));
        assert_eq!(found.tools, ["some-tool"]);
    }
}

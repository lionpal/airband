//! Speech from SSML: the words go up as an SSML document and raw PCM comes back. Everything about the service
//! is its row's to say: where it is reached (`url`, which may name his settings in braces), in which language
//! the voice is addressed (`language`), how the key is presented (`auth`), what else it must be sent
//! (`headers`, such as the sound format it is asked for) and the rate of what comes back (`rate`).
use super::{Made, Reach, Synth, Voicing};
use airband_core::providers::{By, Interface, Job, Provider, Use};
use std::time::Duration;

pub(super) const VOICING: Voicing = Voicing { is: Interface { name: "ssml", can: &[], told: &[crate::models::field::URL.name(), crate::models::field::LANGUAGE.name(), crate::models::field::AUTH.name(), crate::models::field::RATE.name()] }, make };

fn make(voice: &Use, by: &By, provider: &Provider) -> Made {
    let reach = Reach::of(voice, by, provider, Duration::from_secs(30))?;
    Ok(Box::new(Ssml { language: by.text(crate::models::field::LANGUAGE).into(), voice: voice.get(Job::Voice, crate::models::field::VOICE.name()), reach }))
}

struct Ssml {
    reach: Reach,
    language: String,
    voice: String,
}

impl Synth for Ssml {
    fn rate(&self) -> u32 {
        self.reach.rate
    }
    fn service(&self) -> &super::Answering {
        &self.reach.service
    }
    fn speak(&self, text: &str, sink: &mut dyn FnMut(&[u8]), _mark: &mut dyn FnMut(u32, u32), stop: &dyn Fn() -> bool) -> Result<(), String> {
        let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;");
        let ssml = format!("<speak version='1.0' xml:lang='{}'><voice name='{}'>{escaped}</voice></speak>", self.language, self.voice);
        let res = self.reach.sent(self.reach.post().header("User-Agent", "airband").bytes("application/ssml+xml", ssml.into_bytes()))?;
        super::pump(res.into_body().into_reader(), sink, stop)
    }
}

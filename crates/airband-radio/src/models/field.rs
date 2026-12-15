//! The names of the fields of a row's `with` that this build reads, each written once: a model row's, and a
//! voice or listening service's `by`. Some are also the name of a setting he gives (`URL`, `VOICE`), read
//! by `.name()`. A test holds airband's own rows to these names (`a_row_says_only_what_the_phone_reads`).

airband_core::row_keys! {
    #[allow(dead_code)]
    pub(crate) enum Field {
        Usual = airband_core::catalog::ModelKey::Usual.name(),
        LicenseUrl = "license_url",
        Prepare = "prepare",
        PrepareMinutes = "prepare_minutes",
        DownloadPart = "download_part",
        MinOs = "min_os",
        Rate = "rate",
        Voice = "voice",
        Headers = "headers",
        Url = "url",
        Model = "model",
        Language = "language",
        Auth = airband_core::catalog::ByKey::Auth.name(),
        Style = "style",
        Stream = "stream",
        Pass = "pass",
        Lasts = "lasts",
        MostPhrases = "most_phrases",
        Quant = "quant",
        Lang = "lang",
        Device = "device",
        FormOf = "form_of",
    }
}

/// A model row: the one to start with for its job.
pub(crate) const USUAL: Field = Field::Usual;
/// Where to read the license before choosing a model.
pub(crate) const LICENSE_URL: Field = Field::LicenseUrl;
/// A model row: what the device does once before first use, in words for him.
pub(crate) const PREPARE: Field = Field::Prepare;
/// A model row: the longest that work takes the first time, as measured on a phone, in minutes.
pub(crate) const PREPARE_MINUTES: Field = Field::PrepareMinutes;
/// A model row that is got ready after its download: the part of the way to ready its download is, from 0 to
/// 1, as the two were measured on a phone.
pub(crate) const DOWNLOAD_PART: Field = Field::DownloadPart;
/// A model row: the model it is another form of, for devices that cannot run that one (Phonon for ONNX Runtime
/// where Core ML is not). Where that one is the one to start with but cannot run, this one is.
pub(crate) const FORM_OF: Field = Field::FormOf;
/// A model row: the lowest system it runs on, for each kind of device.
pub(crate) const MIN_OS: Field = Field::MinOs;
/// A voice: the rate of its sound.
pub(crate) const RATE: Field = Field::Rate;
/// A voice service's setting: which of its voices speaks.
pub(crate) const VOICE: Field = Field::Voice;
/// A service row: further headers each request carries.
pub(crate) const HEADERS: Field = Field::Headers;
/// A service's setting: where it is reached.
pub(crate) const URL: Field = Field::Url;
/// A service's setting: which of its models does the work.
pub(crate) const MODEL: Field = Field::Model;
/// A listening service's setting, or a voice row's: the language he speaks.
pub(crate) const LANGUAGE: Field = Field::Language;
/// A service row: how his key is presented.
pub(crate) const AUTH: Field = Field::Auth;
/// A voice row: how the words are to be said, sent beside them and never spoken.
pub(crate) const STYLE: Field = Field::Style;
/// A live listening row: where its stream is reached.
pub(crate) const STREAM: Field = Field::Stream;
/// A live listening row: where a pass for the stream is asked for.
pub(crate) const PASS: Field = Field::Pass;
/// A live listening row: how long a pass it is asked for is to last, in seconds.
pub(crate) const LASTS: Field = Field::Lasts;
/// A live listening row: the most names to expect it takes, when it takes no more than some.
pub(crate) const MOST_PHRASES: Field = Field::MostPhrases;
/// A model row for the device's own voice: how its weights are packed, its language, and what runs it.
#[cfg(feature = "phonon")]
pub(crate) const QUANT: Field = Field::Quant;
#[cfg(feature = "phonon")]
pub(crate) const LANG: Field = Field::Lang;
#[cfg(feature = "phonon")]
pub(crate) const DEVICE: Field = Field::Device;

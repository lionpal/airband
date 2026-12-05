//! What the device this runs on is called in the words he reads. The core was written for the phone, and the same
//! words now reach the Mac and Windows apps, where "this phone" is wrong. The host says what it is once, as the
//! desk opens ([`crate::HostDevice::os`]); many of the words are built where the host cannot be seen (a file that
//! could not be read, an error said by the link), so they read it here.
use std::sync::OnceLock;

/// What this device is, as far as the words go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Device {
    Phone,
    Computer,
}

/// This device, from when the desk opens. One process is one app on one device, so it is set once.
static HERE: OnceLock<Device> = OnceLock::new();

#[cfg(test)]
thread_local! {
    /// A test's own device, on its own thread alone: tests run side by side, and one saying "computer" must not
    /// change the words another checks.
    static AS_IF: std::cell::Cell<Option<Device>> = const { std::cell::Cell::new(None) };
}

impl Device {
    /// The device a host's system (`HostDevice::os`) is: a phone for the phones' systems, a computer for every
    /// other.
    pub(crate) fn of(os: &str) -> Device {
        match os {
            "ios" | "android" => Device::Phone,
            _ => Device::Computer,
        }
    }

    /// This device. Until a desk says otherwise (unit tests, the command line) it is the phone, whose words were
    /// the first and stay as they were.
    pub(crate) fn here() -> Device {
        #[cfg(test)]
        if let Some(device) = AS_IF.with(std::cell::Cell::get) {
            return device;
        }
        HERE.get().copied().unwrap_or(Device::Phone)
    }

    /// Its name in a sentence: "this {word}".
    pub(crate) fn word(self) -> &'static str {
        match self {
            Device::Phone => "phone",
            Device::Computer => "computer",
        }
    }

    /// The phone's words or a computer's, where more than the name changes between them.
    pub(crate) fn says<T>(self, phone: T, computer: T) -> T {
        match self {
            Device::Phone => phone,
            Device::Computer => computer,
        }
    }
}

/// The desk opened on a device with this system: words from now on name it. Tests open desks of every kind at
/// once, so in them it is left alone, and each test that cares says its device with [`as_if`].
pub(crate) fn opened_on(os: &str) {
    if cfg!(not(test)) {
        // a second desk in the same app is on the same device
        HERE.get_or_init(|| Device::of(os));
    }
}

/// What `words` gives on `device`, on this thread.
#[cfg(test)]
pub(crate) fn as_if<T>(device: Device, words: impl FnOnce() -> T) -> T {
    let before = AS_IF.with(|d| d.replace(Some(device)));
    let out = words();
    AS_IF.with(|d| d.set(before));
    out
}

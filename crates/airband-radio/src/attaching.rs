//! What he attaches, as the host makes it ready to send: how large a photo or a video is made, what each is
//! called, how many he can pick at once, and where the handles of a trim may go. A photo is shrunk in `shrink`; a
//! video the host makes with its system, to the size here.

/// How many pixels a photo is made on its long side, at most: a 12-megapixel camera's whole width, so small
/// writing in a photo of a screen or a page is still sharp when he or an agent looks closely. It comes to 3 or
/// 4 MB, which goes in parts like any file.
const PHOTO_LONG_SIDE: u32 = 4096;
/// How a photo is kept: JPEG at this quality, from 0 to 1.
const PHOTO_QUALITY: f64 = 0.92;
/// How many he can pick from his whole library at once, and from the row of recent ones.
const MOST_AT_ONCE: u32 = 30;
/// The most one message carries, as his computer takes them.
const MOST_IN_MESSAGE: u32 = 100;
const RECENT_AT_ONCE: u32 = 1;
/// The small picture of each in the tray: square, this many pixels on a side. A video's is made from a frame
/// taken no larger than this.
const THUMB_SIDE: u32 = 200;
const FRAME_SIDE: u32 = 400;
/// The least of a video a trim keeps, in seconds: a second, or all of a clip that is shorter.
const TRIM_LEAST: f64 = 1.0;
/// A trim whose handles are this close to the ends, in seconds, keeps all of it.
const TRIM_WHOLE_WITHIN: f64 = 0.05;

/// What he can attach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AttachKind {
    Photo,
    Video,
}

/// The size a video is made, as the host's system offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum VideoSize {
    /// 960 by 540: a minute of it is around a tenth of what the camera recorded.
    Qhd960x540,
}

/// How what he attaches is made ready to send.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AttachRules {
    /// What he can pick.
    pub kinds: Vec<AttachKind>,
    /// A photo is made no larger than this on its long side, in pixels, and kept as JPEG at this quality.
    pub photo_long_side: u32,
    pub photo_quality: f64,
    /// A video is made this size. One that cannot be made smaller is not sent: the whole recording never goes in
    /// its place.
    pub video_size: VideoSize,
    /// How many he picks at once from his whole library, and from the row of recent ones.
    pub most_at_once: u32,
    pub recent_at_once: u32,
    /// How many the tray holds for one message: one more is not taken, and he is told.
    pub most_in_message: u32,
    /// The small picture in the tray, square, this many pixels on a side; a video's frame for it taken no
    /// larger than `frame_side`.
    pub thumb_side: u32,
    pub frame_side: u32,
    /// The most one file may be, in bytes: one larger is refused before any of it is sent
    /// ([`attach_refusal`]).
    pub most_bytes: u64,
}

/// How what he attaches is made ready to send.
#[uniffi::export]
pub fn attach_rules() -> AttachRules {
    AttachRules { kinds: vec![AttachKind::Photo, AttachKind::Video], photo_long_side: PHOTO_LONG_SIDE, photo_quality: PHOTO_QUALITY, video_size: VideoSize::Qhd960x540, most_at_once: MOST_AT_ONCE, recent_at_once: RECENT_AT_ONCE, most_in_message: MOST_IN_MESSAGE, thumb_side: THUMB_SIDE, frame_side: FRAME_SIDE, most_bytes: airband_core::radio::rules::ATTACHMENT_MOST }
}

/// Why a file of `bytes` cannot be attached, in words for him: it is larger than his computer takes. Nothing when
/// it can. The host asks before it copies a file he picked; [`crate::Desk::attach`] keeps to it as well.
#[uniffi::export]
pub fn attach_refusal(bytes: u64) -> Option<String> {
    airband_core::radio::rules::too_large(bytes)
}

/// What the `number`th thing he attached is called when it is sent: its ending says what it is.
#[uniffi::export]
pub fn attach_name(kind: AttachKind, number: u32) -> String {
    match kind {
        AttachKind::Photo => format!("photo-{number}.jpg"),
        AttachKind::Video => format!("video-{number}.mp4"),
    }
}

/// The least a trim keeps of a clip `length` seconds long: a second, or all of a clip that is shorter.
fn least(length: f64) -> f64 {
    TRIM_LEAST.min(length.max(0.0))
}

/// Where the start handle of a trim goes when he drags it to `wanted`, with the end where it is: inside the
/// clip, before the end by at least the least a trim keeps.
#[uniffi::export]
pub fn trim_start(wanted: f64, end: f64, length: f64) -> f64 {
    wanted.max(0.0).min((end - least(length)).max(0.0))
}

/// Where the end handle goes when he drags it to `wanted`, with the start where it is.
#[uniffi::export]
pub fn trim_end(wanted: f64, start: f64, length: f64) -> f64 {
    wanted.min(length).max((start + least(length)).min(length))
}

/// The part of a clip `length` seconds long that a trim from `start` to `end` keeps. Nothing when it keeps all of
/// it: the same as never trimmed.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct TrimKept {
    pub start: f64,
    pub end: f64,
}
#[uniffi::export]
pub fn trim_kept(start: f64, end: f64, length: f64) -> Option<TrimKept> {
    (start > TRIM_WHOLE_WITHIN || end < length - TRIM_WHOLE_WITHIN).then_some(TrimKept { start, end })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trim_keeps_at_least_a_second_inside_the_clip_and_one_that_keeps_it_all_is_no_trim() {
        // the start stops a second before the end, and never goes before the clip
        assert_eq!(trim_start(9.5, 10.0, 30.0), 9.0);
        assert_eq!(trim_start(-2.0, 10.0, 30.0), 0.0);
        assert_eq!(trim_start(4.0, 10.0, 30.0), 4.0);
        // the end stops a second after the start, and never goes past the clip
        assert_eq!(trim_end(4.2, 4.0, 30.0), 5.0);
        assert_eq!(trim_end(40.0, 4.0, 30.0), 30.0);
        // a clip shorter than a second is kept whole
        assert_eq!(trim_start(0.3, 0.5, 0.5), 0.0);
        assert_eq!(trim_end(0.1, 0.0, 0.5), 0.5);
        // handles at the ends keep all of it: no trim
        assert_eq!(trim_kept(0.02, 29.97, 30.0), None);
        assert_eq!(trim_kept(2.0, 29.97, 30.0), Some(TrimKept { start: 2.0, end: 29.97 }));
        assert_eq!(trim_kept(0.0, 20.0, 30.0), Some(TrimKept { start: 0.0, end: 20.0 }));
    }

    #[test]
    fn what_he_attaches_is_named_by_its_kind_and_number_and_made_to_the_sizes_said() {
        assert_eq!((attach_name(AttachKind::Photo, 2).as_str(), attach_name(AttachKind::Video, 3).as_str()), ("photo-2.jpg", "video-3.mp4"));
        let rules = attach_rules();
        assert_eq!(rules.kinds, [AttachKind::Photo, AttachKind::Video]);
        assert!(rules.photo_quality > 0.0 && rules.photo_quality <= 1.0);
        assert_eq!((rules.photo_long_side, rules.photo_quality), (4096, 0.92), "sharp enough to read writing in a photo");
        assert!(rules.recent_at_once <= rules.most_at_once && rules.thumb_side <= rules.frame_side);
    }

    #[test]
    fn a_file_larger_than_his_computer_takes_is_refused_before_it_is_sent() {
        let most = attach_rules().most_bytes;
        assert_eq!(attach_refusal(most), None);
        assert_eq!(attach_refusal(12_000), None);
        assert_eq!(attach_refusal(most + 1).as_deref(), Some("This file is over 600 MB, too big to send."));
    }
}

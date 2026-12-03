//! A record a tool keeps one JSON line at a time (a transcript), read from a place in it onward: the one reader
//! of such files for every tool.
use std::path::Path;

/// Where reading starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    /// At the start of a line.
    LineStart,
    /// Anywhere: what is left of the line it lands in is not a line, and is passed over. A place right after a
    /// newline is the start of a line, and nothing is passed over.
    Anywhere,
}

/// Hand each whole line from byte `from` up to byte `to` to `each`, newline and all, and say where the last
/// whole line ended. A line still being written (no newline yet) is left for the next look, and so is whatever
/// follows a part that could not be read. A long file costs the memory of one part and one line. Nothing when
/// the place could not be gone to.
pub(crate) fn whole_lines(path: &Path, from: u64, to: u64, start: From, mut each: impl FnMut(&[u8])) -> Option<u64> {
    const PART: u64 = 1 << 20;
    // from one byte before, so a place right after a newline passes over only that newline
    let mut passing = start == From::Anywhere && from > 0;
    let first = if passing { from - 1 } else { from };
    let (mut at, mut read_to, mut line) = (first, first, Vec::new());
    let reached = |at: u64, passing: bool| if passing { from } else { at };
    loop {
        let want = PART.min(to.saturating_sub(read_to));
        if want == 0 {
            return Some(reached(at, passing));
        }
        let part = match airband_io::files::read_part(path, read_to, want) {
            Ok(part) => part,
            Err(_) if read_to == first => return None,
            Err(_) => return Some(reached(at, passing)),
        };
        if part.is_empty() {
            return Some(reached(at, passing));
        }
        read_to += part.len() as u64;
        let mut rest = part.as_slice();
        while let Some(end) = rest.iter().position(|b| *b == b'\n') {
            line.extend_from_slice(&rest[..=end]);
            at += line.len() as u64;
            if !std::mem::take(&mut passing) {
                each(&line);
            }
            line.clear();
            rest = &rest[end + 1..];
        }
        line.extend_from_slice(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_lines_are_read_across_parts_and_a_line_still_being_written_is_left() {
        let path = std::env::temp_dir().join(format!("airband-lines-{}.jsonl", crate::config::random_hex(6)));
        let long = "x".repeat(1024 * 1024 + 300);
        std::fs::write(&path, format!("one\n{long}\nthree\nhalf")).unwrap();
        let mut seen = Vec::new();
        let at = whole_lines(&path, 0, u64::MAX, From::LineStart, |line| seen.push(line.len())).unwrap();
        assert_eq!(seen, [4, long.len() + 1, 6]);
        assert_eq!(at, (4 + long.len() + 1 + 6) as u64, "the half line is left for next time");
        assert!(whole_lines(&path.with_extension("gone"), 0, u64::MAX, From::LineStart, |_| {}).is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_from_anywhere_what_is_left_of_a_line_is_passed_over_and_a_line_start_is_kept() {
        let path = std::env::temp_dir().join(format!("airband-lines-{}.jsonl", crate::config::random_hex(6)));
        std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
        let read = |from, to| {
            let mut seen = Vec::new();
            let at = whole_lines(&path, from, to, From::Anywhere, |l| seen.push(String::from_utf8_lossy(l).trim_end().to_string())).unwrap();
            (seen, at)
        };
        // in the middle of "one": it is passed over
        assert_eq!(read(1, u64::MAX), (vec!["two".to_string(), "three".into()], 14));
        // right at the start of "two": nothing is passed over
        assert_eq!(read(4, u64::MAX), (vec!["two".to_string(), "three".into()], 14));
        // up to a place: no further, and a line cut there is left
        assert_eq!(read(0, 10), (vec!["one".to_string(), "two".into()], 8));
        // no line starts before the end: nothing, from where it was
        assert_eq!(read(10, u64::MAX), (Vec::<String>::new(), 14), "a place in the last line passes it over");
        assert_eq!(read(9, 13), (Vec::<String>::new(), 9), "with no whole line, nothing, from where it was");
        let _ = std::fs::remove_file(&path);
    }
}

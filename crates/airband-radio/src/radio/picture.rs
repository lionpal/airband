//! A picture in the chat, fetched from his computer in parts and kept on the device.
use super::*;

impl Radio {
    /// A picture, as a JPEG file on the device: fetched from the tower the first time and kept, so it is there
    /// at once afterwards and without a connection. Returns the file's path. Blocks: call it off the main thread.
    pub(crate) fn picture(&self, id: String) -> Result<String, RadioError> {
        // a picture's id is the hex its computer gave it: anything else names no picture there
        if !airband_core::encode::is_hex(&id, 1..=128) {
            return Err(RadioError::gone("picture"));
        }
        let file = self.store.pictures().join(format!("{id}.jpg"));
        if file.is_file() {
            return Ok(file.display().to_string());
        }
        let unread = || crate::choices::told("Your computer sent a picture that could not be read.");
        let first = self.link.call::<at::Picture>(Some(&id), &wire::PartQuery { from: 0 }, &Nothing {})?;
        let mut bytes = airband_core::encode::unbase64(&first.data).ok_or_else(unread)?;
        // A picture is a few MB, so dozens of parts, each a round trip to his computer: once the first says how
        // long the whole is, the rest are asked for several at once, as a video's are.
        if let Some(total) = first.total.filter(|_| !first.done) {
            if first.next as usize != bytes.len() || bytes.len() != airband_core::radio::PICTURE_PART {
                return Err(crate::choices::told("Your computer sent only part of that picture."));
            }
            airband_io::files::make_folder(&self.store.pictures()).map_err(|_| RadioError::here("keep that picture", self.host.device_kind()))?;
            self.fetch_after::<at::Picture>(&id, total, Some(&bytes), &file, "picture", |_| {})?;
            return Ok(file.display().to_string());
        }
        // a tower too old to say how long the whole is: one part after another
        let (mut done, mut from) = (first.done, first.next);
        if !done && from == 0 {
            return Err(crate::choices::told("Your computer sent only part of that picture."));
        }
        while !done {
            let part = self.link.call::<at::Picture>(Some(&id), &wire::PartQuery { from }, &Nothing {})?;
            bytes.extend(airband_core::encode::unbase64(&part.data).ok_or_else(unread)?);
            // a part that moves nothing forward and is not the last would loop for ever: what came is only
            // part of the picture, and none of it is kept
            if !part.done && part.next <= from {
                return Err(crate::choices::told("Your computer sent only part of that picture."));
            }
            (done, from) = (part.done, part.next);
        }
        airband_io::files::write_atomic(&file, &bytes).map_err(|_| RadioError::here("keep that picture", self.host.device_kind()))?;
        Ok(file.display().to_string())
    }
}

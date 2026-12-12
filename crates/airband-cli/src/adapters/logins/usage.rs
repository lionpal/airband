//! Run a tool's usage query from the synchronous account reader.
use airband_core::radio::Limit;
use std::{future::Future, time::Duration};

pub(crate) type ReadUsage = fn(&[Option<Vec<u8>>]) -> Result<Vec<Limit>, &'static str>;

pub(crate) fn native<F>(query: F) -> Result<Vec<Limit>, &'static str>
where F: Future<Output = Option<Vec<Limit>>> + Send + 'static {
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| "Usage could not be checked.")?;
        rt.block_on(async { tokio::time::timeout(Duration::from_secs(30), query).await.ok().flatten().ok_or("Usage could not be read from the tool.") })
    }).join().unwrap_or(Err("Usage could not be checked."))
}

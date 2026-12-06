//! A secret the relay reads from AWS Secrets Manager by its name: the admin page's sign-in (admin.rs) and the App
//! Store Connect key TestFlight invites are sent with (testflight.rs). Read each time it is asked for, so a new
//! value works at once; nothing of it is kept here.
use crate::dynamo::{Dynamo, Failed};
use std::sync::Arc;

/// Where a secret comes from.
pub(crate) enum Source {
    /// No secret is named: what it is for is not set up.
    Unnamed,
    /// The secret by this name, in the region the relay's AWS client is for.
    Named { aws: Arc<Dynamo>, name: String },
    /// A test's: the secret's text, or nothing for one that is not there.
    #[cfg(test)]
    Given(Option<String>),
}

/// What reading a secret came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Read {
    /// No secret is named.
    Unnamed,
    /// Secrets Manager has no secret by that name.
    Absent,
    /// Its text.
    Text(String),
}

impl Source {
    /// The secret the setting `name` names, if it names one. One named with no AWS client to read it with (no
    /// region is set) is an error, with the reason.
    pub(crate) fn from_env(setting: &str, aws: Option<&Arc<Dynamo>>) -> Result<Source, String> {
        let Some(name) = crate::var(setting) else { return Ok(Source::Unnamed) };
        let aws = aws.ok_or_else(|| format!("{setting} is set, so set AWS_REGION to the region the secret is in"))?;
        Ok(Source::Named { aws: aws.clone(), name })
    }
    /// Its name, when one is named.
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Source::Named { name, .. } => Some(name),
            Source::Unnamed => None,
            #[cfg(test)]
            Source::Given(_) => Some("a test's"),
        }
    }
    /// Read it now.
    pub(crate) async fn read(&self) -> Result<Read, Failed> {
        let text = match self {
            Source::Unnamed => return Ok(Read::Unnamed),
            Source::Named { aws, name } => aws.secret(name).await?,
            #[cfg(test)]
            Source::Given(text) => text.clone(),
        };
        Ok(text.map_or(Read::Absent, Read::Text))
    }
}

//! The names a row's `with` says things under. Each reader of a `with` (the code for a coding tool, an
//! interface for a service, an engine on the phone) names the ones it reads in an enum of its own made by
//! [`row_keys!`](crate::row_keys), so a name written wrong in code does not build, and a test of that reader
//! holds airband's own rows to the names it knows: one written wrong in a row is caught there. A row is read
//! through these and nothing else.

/// The names one reader of a row's `with` knows.
pub trait Key: Copy + 'static {
    /// Every one, by its name in the row.
    const NAMES: &'static [&'static str];
    /// Its name in the row.
    fn name(self) -> &'static str;
}

/// An enum of the names one reader of a row's `with` knows, each with its name in the row:
/// `row_keys! { pub enum Own { Program = "program", Home = "home" } }`.
#[macro_export]
macro_rules! row_keys {
    ($(#[$m:meta])* $vis:vis enum $name:ident { $($(#[$vm:meta])* $v:ident = $k:expr),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        $vis enum $name {
            $($(#[$vm])* $v,)+
        }
        impl $name {
            /// Its name in the row.
            #[allow(dead_code)]
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$v => $k,)+
                }
            }
        }
        impl $crate::catalog::Key for $name {
            const NAMES: &'static [&'static str] = &[$($k,)+];
            fn name(self) -> &'static str {
                $name::name(self)
            }
        }
    };
}

/// The names in a row's `with` that none of these readers knows: each was written wrong, or is read by
/// nothing.
pub fn unknown<'a>(with: impl IntoIterator<Item = &'a String>, known: &[&[&str]]) -> Vec<&'a str> {
    with.into_iter().map(String::as_str).filter(|k| !known.iter().any(|names| names.contains(k))).collect()
}

crate::row_keys! {
    /// What any coding tool's row may say that code for every tool reads: where the tool keeps its files, the
    /// program, what its words for its tools are, and where its account is said. Everything else a tool's row
    /// says is read only by that tool's own code, under names of its own.
    pub enum ToolKey {
        /// Its folder under his home.
        Home = "home",
        /// The variable that moves that folder.
        HomeEnv = "home_env",
        /// Its program, by name.
        Program = "program",
        /// Where under its folder it keeps the state of its sessions.
        State = "state",
        /// Where its account is said ([`crate::identity::sources`]).
        AccountId = "account_id",
        /// What it calls each of its tools, and how each is shown.
        Tools = "tools",
        /// How its own user-level settings list the MCP servers its agents can call, so airband's can be put
        /// there and taken out (`adapters/mcp_servers.rs` reads its shape).
        McpServers = "mcp_servers",
        /// How it names the ways a turn fails, each as airband's kind of failure (`crate::failure::Failure`): a
        /// code it adds later is read once a later catalogue names it.
        Failures = "failures",
        /// Where its words for a failed turn say when the account's allowance comes back: a moment after a
        /// mark at their end (`moment_after`), or a phrase after words of its own (`resets`). Read by the
        /// adapters (`adapters/resets.rs`), so no code holds how one tool writes them.
        FailureWords = "failure_words",
        /// Where it keeps the login it is signed in with, and how he signs in to another, so `airband accounts`
        /// can keep several and switch between them for any tool (`adapters/logins.rs` reads its shape).
        Logins = "logins",
        /// Where it keeps the titles it makes for its sessions by itself, so a chat he did not name is called by
        /// its tool's title (`adapters/titles.rs` reads its shape). Read, never written.
        Titles = "titles",
        /// How its own chat input looks in a terminal when it is open and nothing is typed in it, so airband
        /// types his words there only then (`screen::input_open` reads its shape): the words on its last line
        /// while it is open (`ready`), and what its empty input shows (`empty`). In the row, not the code, so a
        /// tool that rewords its screen is followed without a new airband.
        TerminalInput = "terminal_input",
        /// The environment airband sets for every program of this tool it starts itself (an agent it holds, a
        /// question it asks the tool): for a tool that tells such a program from his own by a variable.
        OwnEnv = "own_env",
    }
}

crate::row_keys! {
    /// What a phone model's row may say beyond its fields: read by the phone (`airband-radio`'s
    /// `models::field`), and `usual` by the catalogue's own check too.
    pub enum ModelKey {
        /// The model used for its job until he picks one.
        Usual = "usual",
    }
}

crate::row_keys! {
    /// What any interface's `by` may say that is read here, for every interface: how a key is presented
    /// ([`crate::providers::By::auth`]). Each interface reads the rest under names of its own.
    pub enum ByKey {
        Auth = "auth",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    crate::row_keys! {
        enum Own {
            Program = "program",
            Sessions = "sessions",
        }
    }

    #[test]
    fn a_name_is_its_name_in_the_row_and_one_no_reader_knows_is_named() {
        assert_eq!((Own::Program.name(), Own::Sessions.name(), Own::NAMES), ("program", "sessions", &["program", "sessions"][..]));
        let with: Vec<String> = ["program", "sesions", "home"].map(String::from).into();
        assert_eq!(unknown(&with, &[Own::NAMES, ToolKey::NAMES]), ["sesions"]);
    }
}

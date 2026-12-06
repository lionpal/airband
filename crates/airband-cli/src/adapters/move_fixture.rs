//! A made-up tool whose sessions move, for the tests of moving: a session is the files in `.sessions/<id>/` of the
//! folder it works in, and it arrives in `.sessions/<id>/` of the folder it moves to, with `was` written beside.
#![expect(clippy::disallowed_methods, reason = "a test fixture's own files")]
use super::{Harness, Moves, Moving, Placing, Ran, Said};
use airband_core::agent::Agent;
use std::path::Path;

pub(crate) const NAME: &str = "move-test";

pub(crate) static ADAPTER: Harness = Harness { moves: Some(&MOVES), ran: Some(ran), ..Harness::named(NAME) };
static MOVES: Moves = Moves { files, place };

fn ran(_: &Agent) -> Ran {
    Ran { model: Said::Unset, effort: Said::Unset, mode: Said::Unset }
}

fn files(agent: &Agent) -> Result<Moving, String> {
    let dir = Path::new(agent.cwd.as_deref().ok_or("no folder")?).join(".sessions").join(&agent.id);
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.filter_map(Result::ok).map(|e| (format!("{}/{}", agent.id, e.file_name().to_string_lossy()), std::fs::read(e.path()).unwrap())).collect();
    files.sort();
    Ok(Moving { session: agent.id.clone(), files })
}

fn place(p: &Placing) -> Result<(), String> {
    let dir = Path::new(p.cwd).join(".sessions");
    for (name, bytes) in p.files {
        let to = name.split('/').fold(dir.clone(), |at, part| at.join(part));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
    }
    std::fs::write(dir.join(p.session).join("was"), p.was).unwrap();
    Ok(())
}

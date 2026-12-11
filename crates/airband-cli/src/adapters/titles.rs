//! The title a coding tool made for one of its sessions by itself, where its row says it keeps them (`titles`):
//! read so a chat he did not name is called by its tool's own title, never by a number when it has one. Read
//! only; airband never writes a title.
use airband_core::identity::Under;

/// Where a tool keeps the titles of its sessions.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Kept {
    /// A table of an SQLite file: in the row whose `id` column is the session's, its `title` column.
    Sqlite { file: String, under: Under, table: String, id: String, title: String },
    /// A file of one JSON object a line: in the last line whose `id` field is the session's, its `title` field.
    Jsonl { file: String, under: Under, id: String, title: String },
}

/// How much of the end of a file of lines is read, in bytes: the newest titles are at its end.
const LINES_READ: u64 = 512 * 1024;

/// The title the tool made for this session of its, by the tool's own id for the session. Nothing when its row
/// says nowhere, or there is none yet.
pub(crate) fn made(tool: &str, session: &str) -> Option<String> {
    let kept: Kept = serde_json::from_value(super::tool_row(tool)?.said(airband_core::catalog::ToolKey::Titles)?.clone()).ok()?;
    made_in(&kept, &|under| match under {
        Under::Home => super::tool_home(tool),
        Under::User => crate::config::home(),
    }, session)
}

fn made_in(kept: &Kept, folder: &dyn Fn(Under) -> std::path::PathBuf, session: &str) -> Option<String> {
    let found = match kept {
        Kept::Sqlite { file, under, table, id, title } => {
            use rusqlite::{Connection, OpenFlags};
            let path = folder(*under).join(file);
            if [table, id, title].iter().any(|n| n.contains('"')) || !path.is_file() {
                return None;
            }
            let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
            db.query_row(&format!("SELECT \"{title}\" FROM \"{table}\" WHERE \"{id}\" = ?1"), [session], |r| r.get::<_, String>(0)).ok()
        }
        Kept::Jsonl { file, under, id, title } => {
            let path = folder(*under).join(file);
            let size = airband_io::files::metadata(&path).ok()?.len();
            let bytes = airband_io::files::read_part(&path, size.saturating_sub(LINES_READ), LINES_READ).ok()?;
            String::from_utf8_lossy(&bytes)
                .lines()
                .rev()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find(|v| v[id.as_str()].as_str() == Some(session))
                .and_then(|v| v[title.as_str()].as_str().map(String::from))
        }
    };
    found.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("airband-titles-{}", crate::config::random_hex(4)));
        airband_io::files::make_folder(&d).unwrap();
        d
    }

    /// A title in a file of lines is the last one written for the session, and one for another session is not it.
    #[test]
    fn a_title_in_a_file_of_lines_is_the_last_one_for_the_session() {
        let d = folder();
        std::fs::write(d.join("index.jsonl"), "{\"id\":\"s1\",\"name\":\"First go\"}\n{\"id\":\"s2\",\"name\":\"Other\"}\n{\"id\":\"s1\",\"name\":\" Fix the  login \"}\n").unwrap();
        let kept = Kept::Jsonl { file: "index.jsonl".into(), under: Under::User, id: "id".into(), title: "name".into() };
        let at = |_: Under| d.clone();
        assert_eq!(made_in(&kept, &at, "s1").as_deref(), Some("Fix the login"));
        assert_eq!(made_in(&kept, &at, "s3"), None);
        airband_io::files::remove_folder(&d).ok();
    }

    /// A title in a table is the session's row's, and an empty one is none.
    #[test]
    fn a_title_in_a_table_is_the_sessions_rows() {
        let d = folder();
        let db = rusqlite::Connection::open(d.join("t.db")).unwrap();
        db.execute_batch("CREATE TABLE convs (cid TEXT PRIMARY KEY, title TEXT NOT NULL DEFAULT ''); INSERT INTO convs VALUES ('c1', 'Photo sorter'), ('c2', '');").unwrap();
        drop(db);
        let kept = Kept::Sqlite { file: "t.db".into(), under: Under::Home, table: "convs".into(), id: "cid".into(), title: "title".into() };
        let at = |_: Under| d.clone();
        assert_eq!(made_in(&kept, &at, "c1").as_deref(), Some("Photo sorter"));
        assert_eq!(made_in(&kept, &at, "c2"), None);
        assert_eq!(made_in(&kept, &at, "c9"), None);
        airband_io::files::remove_folder(&d).ok();
    }

    /// Each of airband's own rows that says where its titles are says it in a shape that reads.
    #[test]
    fn every_rows_titles_read() {
        for tool in &airband_core::catalog::built().tools {
            if let Some(t) = tool.said(airband_core::catalog::ToolKey::Titles) {
                serde_json::from_value::<Kept>(t.clone()).unwrap_or_else(|e| panic!("{}: {e}", tool.id));
            }
        }
    }
}

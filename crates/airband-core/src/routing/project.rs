//! Which project a team is, the same on every computer of his: the project's git remote when it has one, else
//! its folder's place under his home, else (a team he made by name, with no folder) that name. Each computer works
//! it out alone from what is on its own disk, so two computers with the same project agree on it without asking
//! each other, and a phone puts their agents in one room.
use super::*;

/// Which project a team is, the same on every computer of his ([`TeamKey::of_remote`], [`TeamKey::of_folder`],
/// [`TeamKey::named`]). Kept and sent as `{ "remote": "github.com/him/shop" }`, `{ "folder": "work/shop" }` or
/// `{ "named": "ideas" }`. It names his projects and folders: its debug form says only which kind it is, and it
/// is never logged.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamKey {
    /// The project's git remote, with no scheme, no user or password, no port and no `.git`, in lower case:
    /// `github.com/him/shop`.
    Remote(String),
    /// A folder that is no git project with a remote: where it is under his home, by its folders' names in lower
    /// case and `/` between them (`work/shop`); its whole path the same way when it is not under his home.
    Folder(String),
    /// A team with no folder, by the name it was made with: one he made from a radio, or a model named.
    Named(String),
}

impl std::fmt::Debug for TeamKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            TeamKey::Remote(_) => "TeamKey::Remote",
            TeamKey::Folder(_) => "TeamKey::Folder",
            TeamKey::Named(_) => "TeamKey::Named",
        })
    }
}

impl TeamKey {
    /// A git remote's address as a key: `https://user:token@GitHub.com:443/him/Shop.git`,
    /// `git@github.com:him/shop.git` and `ssh://git@github.com/him/shop` are all `github.com/him/shop`. Nothing for
    /// a remote on this computer's own disk (a path, `file://`), which is no address another computer shares.
    pub fn of_remote(url: &str) -> Option<TeamKey> {
        let url = url.trim();
        let (authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
            if scheme.eq_ignore_ascii_case("file") {
                return None;
            }
            rest.split_once('/').unwrap_or((rest, ""))
        } else {
            // `[user@]host:path`, as git writes an ssh address: no slash before the colon, and not a drive letter
            let (left, path) = url.split_once(':')?;
            if left.contains('/') || left.contains('\\') || left.chars().count() <= 1 {
                return None;
            }
            (left, path)
        };
        // no user or password, and no port
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        let host = match host.strip_prefix('[') {
            Some(v6) => v6.split_once(']').map_or(v6, |(h, _)| h),
            None => host.split_once(':').map_or(host, |(h, _)| h),
        };
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut path = parts.join("/");
        if path.to_ascii_lowercase().ends_with(".git") {
            path.truncate(path.len() - 4);
        }
        let path = path.trim_end_matches('/');
        if host.is_empty() || path.is_empty() {
            return None;
        }
        Some(TeamKey::Remote(format!("{}/{}", host.to_lowercase(), path.to_lowercase())))
    }

    /// The remote a git project's `config` names: `origin`, else the first one it lists. Nothing when it lists
    /// none, or none that is an address another computer shares ([`TeamKey::of_remote`]).
    pub fn of_git_config(config: &str) -> Option<TeamKey> {
        let mut remotes: Vec<(String, String)> = Vec::new();
        let mut section: Option<String> = None;
        for line in config.lines().map(str::trim) {
            if line.starts_with('[') {
                // `[remote "origin"]`
                section = line.trim_start_matches('[').trim_end_matches(']').trim().strip_prefix("remote").map(|r| r.trim().trim_matches('"').to_string());
                continue;
            }
            let Some(remote) = &section else { continue };
            if let Some((name, value)) = line.split_once('=')
                && name.trim().eq_ignore_ascii_case("url")
            {
                remotes.push((remote.clone(), value.trim().trim_matches('"').to_string()));
            }
        }
        let origin = remotes.iter().find(|(name, _)| name == "origin");
        origin.into_iter().chain(remotes.iter()).find_map(|(_, url)| TeamKey::of_remote(url))
    }

    /// A folder's key by its path: under his home, the part after his home (`under_home`), else its whole path.
    /// Nothing for a path with no folder's name in it (the top of a disk, his home itself).
    pub fn of_folder(path: &str) -> Option<TeamKey> {
        let parts: Vec<String> = path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != "~" && !p.ends_with(':')).map(str::to_lowercase).collect();
        (!parts.is_empty()).then(|| TeamKey::Folder(parts.join("/")))
    }

    /// The key of a team made by name, with no folder.
    pub fn named(name: &TeamName) -> TeamKey {
        TeamKey::Named(name.as_str().to_string())
    }

    /// What a team made for this key alone is called, when nothing else names it: the project's own name (the
    /// remote's last part, the folder's own name), or the name it was made with.
    pub fn name(&self) -> Option<TeamName> {
        match self {
            TeamKey::Remote(path) | TeamKey::Folder(path) => path.rsplit('/').next().and_then(|last| team_names(last).into_iter().next()),
            TeamKey::Named(name) => TeamName::new(name).ok(),
        }
    }

    /// The key as one line of text, the same for the same key: for a phone's room id. Never shown.
    pub fn line(&self) -> String {
        match self {
            TeamKey::Remote(v) => format!("remote:{v}"),
            TeamKey::Folder(v) => format!("folder:{v}"),
            TeamKey::Named(v) => format!("named:{v}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(s: &str) -> Option<String> {
        match TeamKey::of_remote(s) {
            Some(TeamKey::Remote(r)) => Some(r),
            _ => None,
        }
    }

    #[test]
    fn every_way_of_writing_one_remote_is_one_key_and_never_holds_a_password() {
        for url in [
            "https://github.com/him/shop.git",
            "https://github.com/him/shop",
            "https://GitHub.com/Him/Shop.git/",
            "https://user:s3cret-token@github.com/him/shop.git",
            "https://x-access-token:ghp_abc@github.com:443/him/shop",
            "git@github.com:him/shop.git",
            "github.com:him/shop",
            "ssh://git@github.com/him/shop.git",
            "ssh://git@github.com:22/him/shop",
            "git://github.com/him/shop.git",
            "  https://github.com/him//shop.git?x=1#y  ",
        ] {
            assert_eq!(remote(url).as_deref(), Some("github.com/him/shop"), "{url}");
        }
        assert_eq!(remote("https://gitlab.example.com/group/sub/shop.git").as_deref(), Some("gitlab.example.com/group/sub/shop"));
        assert_eq!(remote("ssh://git@[::1]:2222/him/shop").as_deref(), Some("::1/him/shop"));
    }

    #[test]
    fn a_remote_on_this_disk_is_no_key() {
        for url in ["/srv/git/shop.git", "file:///srv/git/shop.git", "../shop", "C:\\git\\shop", "C:/git/shop", "https://github.com/", "", "shop"] {
            assert_eq!(TeamKey::of_remote(url), None, "{url}");
        }
    }

    #[test]
    fn a_git_config_gives_origin_first_then_the_first_remote() {
        let config = "[core]\n\trepositoryformatversion = 0\n[remote \"upstream\"]\n\turl = git@github.com:them/shop.git\n\tfetch = +refs/heads/*:refs/remotes/upstream/*\n[remote \"origin\"]\n\turl = https://github.com/him/shop.git\n[branch \"main\"]\n\tremote = origin\n";
        assert_eq!(TeamKey::of_git_config(config), Some(TeamKey::Remote("github.com/him/shop".into())));
        let no_origin = "[remote \"upstream\"]\n\turl = git@github.com:them/shop.git\n";
        assert_eq!(TeamKey::of_git_config(no_origin), Some(TeamKey::Remote("github.com/them/shop".into())));
        assert_eq!(TeamKey::of_git_config("[core]\n\tbare = false\n"), None);
        assert_eq!(TeamKey::of_git_config("[remote \"origin\"]\n\turl = /srv/shop.git\n"), None);
    }

    #[test]
    fn a_folder_is_keyed_by_where_it_is_under_his_home_and_named_by_its_own_name() {
        assert_eq!(TeamKey::of_folder("Companies/Shop"), Some(TeamKey::Folder("companies/shop".into())));
        assert_eq!(TeamKey::of_folder("Companies\\Shop"), TeamKey::of_folder("companies/shop"), "the same on Windows");
        assert_eq!(TeamKey::of_folder("~/Companies/Shop/"), TeamKey::of_folder("companies/shop"));
        assert_eq!(TeamKey::of_folder("C:\\work\\shop"), Some(TeamKey::Folder("work/shop".into())));
        assert_eq!(TeamKey::of_folder("/"), None);
        assert_eq!(TeamKey::of_folder("~"), None);
        assert_eq!(TeamKey::of_folder("Companies/My-Shop").and_then(|k| k.name()).map(TeamName::into_string).as_deref(), Some("my shop"));
        assert_eq!(TeamKey::of_remote("git@github.com:him/Shop_Front.git").and_then(|k| k.name()).map(TeamName::into_string).as_deref(), Some("shop front"));
        assert_eq!(TeamKey::named(&TeamName::new("ideas").unwrap()).name().map(TeamName::into_string).as_deref(), Some("ideas"));
    }

    #[test]
    fn a_key_is_kept_by_its_kind_and_its_debug_form_names_nothing() {
        let key = TeamKey::Remote("github.com/him/shop".into());
        let text = serde_json::to_string(&key).unwrap();
        assert_eq!(text, r#"{"remote":"github.com/him/shop"}"#);
        assert_eq!(serde_json::from_str::<TeamKey>(&text).unwrap(), key);
        assert!(!format!("{key:?}").contains("shop"));
    }
}

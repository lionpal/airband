//! Tokens on a request: reading one from its `Authorization` header and comparing it with the one wanted. The
//! tower and the relay both do this, here and nowhere else.

/// How a bearer token starts in an `Authorization` header's value: written and read by this one word.
const BEARER: &str = "Bearer ";

/// The token in an `Authorization: Bearer …` header's value. None when there is no header, it is not a bearer
/// token, or the token is empty: an empty token is no token, and never matches one, even an empty one.
pub fn bearer(authorization: Option<&str>) -> Option<&str> {
    authorization.and_then(|v| v.strip_prefix(BEARER)).filter(|t| !t.is_empty())
}

/// Does this `Authorization` header's value show `want`? Never when either is empty.
pub fn shows(authorization: Option<&str>, want: &str) -> bool {
    bearer(authorization).is_some_and(|given| !want.is_empty() && same(given.as_bytes(), want.as_bytes()))
}

/// The `Authorization` header's value that shows `token`: what [`bearer`] reads back.
pub fn as_bearer(token: &str) -> String {
    format!("{BEARER}{token}")
}

/// Are these the same secret? Every byte is compared whatever the outcome, so how long it takes says nothing
/// about how much of a guess was right.
pub fn same(given: &[u8], want: &[u8]) -> bool {
    given.len() == want.len() && given.iter().zip(want).fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bearer_token_is_read_only_from_a_bearer_header_and_compared_whole() {
        assert_eq!(bearer(Some("Bearer abc")), Some("abc"));
        assert_eq!(bearer(Some(&as_bearer("xyz"))), Some("xyz"));
        assert_eq!(bearer(Some("Basic abc")), None);
        assert_eq!(bearer(None), None);
        // an empty token is none, so no header and an empty one never match a token left empty
        assert_eq!(bearer(Some("Bearer ")), None);
        assert!(!shows(Some("Bearer "), "") && !shows(None, "") && !shows(Some("Bearer abc"), ""));
        assert!(shows(Some("Bearer abc"), "abc") && !shows(Some("Bearer abd"), "abc"));
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd") && !same(b"abc", b"abcd") && !same(b"", b"a"));
    }
}

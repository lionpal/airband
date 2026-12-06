//! Apple's signing keys and the tokens signed with them: one way for every key Apple issues the relay (the push
//! service's, and App Store Connect's for TestFlight invites). A key is the text of its `.p8` file, a P-256
//! private key in PKCS#8; a token is a JWT signed with it (ES256).
use airband_core::encode::base64_url;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use serde::Serialize;

/// Why a `.p8` file's text is not a key the relay can sign with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotAKey {
    /// It is not the text of a `.p8` file: no PKCS#8 private key between its marker lines.
    NotP8,
    /// It is a key, but not a P-256 signing key.
    NotP256,
}

impl std::fmt::Display for NotAKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NotAKey::NotP8 => "it is not a .p8 key file's text",
            NotAKey::NotP256 => "it is not a P-256 signing key",
        })
    }
}

/// The key a `.p8` file's text holds. However its lines were kept: an environment variable or a secret may hold
/// them with `\n` written out.
pub(crate) fn p8(text: &str) -> Result<EcdsaKeyPair, NotAKey> {
    let text = text.replace("\\n", "\n");
    let der = rustls_pemfile::pkcs8_private_keys(&mut text.as_bytes()).next().and_then(Result::ok).ok_or(NotAKey::NotP8)?;
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, der.secret_pkcs8_der(), &SystemRandom::new()).map_err(|_| NotAKey::NotP256)
}

/// The key could not sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CannotSign;

/// A JWT of these two parts, signed with `key` (ES256).
pub(crate) fn es256<H: Serialize, C: Serialize>(key: &EcdsaKeyPair, head: &H, claims: &C) -> Result<String, CannotSign> {
    let signed = format!("{}.{}", part(head), part(claims));
    let signature = key.sign(&SystemRandom::new(), signed.as_bytes()).map_err(|_| CannotSign)?;
    Ok(format!("{signed}.{}", base64_url(signature.as_ref())))
}

/// The RSA key a PEM's text holds (PKCS#8, as a Google service account's `private_key` is), however its lines
/// were kept.
pub(crate) fn rsa(text: &str) -> Result<RsaKeyPair, &'static str> {
    let text = text.replace("\\n", "\n");
    let der = rustls_pemfile::pkcs8_private_keys(&mut text.as_bytes()).next().and_then(Result::ok).ok_or("it is not a PKCS#8 key's text")?;
    RsaKeyPair::from_pkcs8(der.secret_pkcs8_der()).map_err(|_| "it is not an RSA key")
}

/// A JWT of these two parts, signed with an RSA `key` (RS256), as Google's token service asks.
pub(crate) fn rs256<H: Serialize, C: Serialize>(key: &RsaKeyPair, head: &H, claims: &C) -> Result<String, CannotSign> {
    let signed = format!("{}.{}", part(head), part(claims));
    let mut signature = vec![0; key.public().modulus_len()];
    key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), signed.as_bytes(), &mut signature).map_err(|_| CannotSign)?;
    Ok(format!("{signed}.{}", base64_url(&signature)))
}

/// One of a token's two JSON parts, as it is sent.
fn part<T: Serialize>(v: &T) -> String {
    base64_url(&serde_json::to_vec(v).expect("a token's typed parts can be written as JSON"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ring::signature::{ECDSA_P256_SHA256_FIXED, KeyPair, UnparsedPublicKey};

    /// A signing key made for a test, as a .p8 file's text, and its public half.
    pub(crate) fn test_key() -> (String, Vec<u8>) {
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, made.as_ref(), &SystemRandom::new()).unwrap();
        let text = airband_core::encode::base64(made.as_ref());
        // as the file has it: marker lines, and the base64 broken into lines
        let lines: Vec<&str> = text.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap()).collect();
        (format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", lines.join("\n")), pair.public_key().as_ref().to_vec())
    }

    /// A token's head and claims, if it is signed by the key whose public half this is.
    pub(crate) fn verified(token: &str, public: &[u8]) -> Option<(serde_json::Value, serde_json::Value)> {
        let parts: Vec<&str> = token.split('.').collect();
        let [head, claims, signature] = parts.as_slice() else { return None };
        let read = |part: &str| airband_core::encode::unbase64_url(part).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
        let signature = airband_core::encode::unbase64_url(signature)?;
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public).verify(format!("{head}.{claims}").as_bytes(), &signature).ok()?;
        Some((read(head)?, read(claims)?))
    }

    #[test]
    fn a_p8_files_text_is_a_key_however_its_lines_were_kept_and_signs_tokens_its_public_half_checks() {
        let (text, public) = test_key();
        let key = p8(&text).unwrap();
        assert!(p8(&text.replace('\n', "\\n")).is_ok());
        assert_eq!(p8("not a key").err(), Some(NotAKey::NotP8));
        let token = es256(&key, &[("alg", "ES256")].into_iter().collect::<std::collections::BTreeMap<_, _>>(), &[("iss", "TEAM")].into_iter().collect::<std::collections::BTreeMap<_, _>>()).unwrap();
        let (head, claims) = verified(&token, &public).unwrap();
        assert_eq!((head["alg"].as_str(), claims["iss"].as_str()), (Some("ES256"), Some("TEAM")));
        assert!(verified(&token, &test_key().1).is_none());
    }
}

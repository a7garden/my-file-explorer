//! 비밀번호를 보내지 않고 안다는 것만 보여 주는 로그인(HTTP Digest)

use md5::{Digest as _, Md5};
use sha2::Sha256;
use std::{
    fmt::Write,
    hash::{BuildHasher, RandomState},
};

pub struct Digest {
    user: String,
    password: String,
    realm: String,
    nonce: String,
    opaque: Option<String>,
    /// 서버가 적은 그대로의 이름
    algorithm: Option<String>,
    is_sha: bool,
    /// 번호표마다 다른 열쇠를 쓰는 방식(`-sess`)
    is_session: bool,
    has_qop: bool,
    count: u32,
}

/// `Digest realm="a", nonce="b"`에서 이름과 값
fn parts(offer: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut rest = offer;
    while let Some((name, after)) = rest.split_once('=') {
        let name = name.trim_matches([',', ' ']).to_ascii_lowercase();
        let after = after.trim_start();
        let (value, next) = match after.strip_prefix('"') {
            Some(inside) => {
                let mut value = String::new();
                let mut letters = inside.char_indices();
                let mut end = inside.len();
                while let Some((at, letter)) = letters.next() {
                    match letter {
                        '"' => {
                            end = at + 1;
                            break;
                        }
                        '\\' => value.extend(letters.next().map(|(_, letter)| letter)),
                        letter => value.push(letter),
                    }
                }
                (value, &inside[end..])
            }
            None => {
                let end = after.find(',').unwrap_or(after.len());
                (after[..end].trim().to_string(), &after[end..])
            }
        };
        found.push((name, value));
        rest = next;
    }
    found
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    bytes.iter().for_each(|byte| {
        let _ = write!(out, "{byte:02x}");
    });
    out
}

fn quote(text: &str) -> String {
    text.replace('\\', r"\\").replace('"', "\\\"")
}

impl Digest {
    /// 서버가 받는다고 한 방법 가운데 아는 것이 있으면 읽는다.
    pub fn read(offers: &[&str], user: &str, password: &str) -> Option<Self> {
        let known = offers.iter().filter_map(|offer| {
            let at = offer.to_ascii_lowercase().find("digest ")?;
            let parts = parts(&offer[at + 7..]);
            let get = |name: &str| parts.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone());
            let algorithm = get("algorithm");
            let kind = algorithm.clone().unwrap_or_default().to_ascii_lowercase();
            let base = kind.trim_end_matches("-sess");
            let qop = get("qop");
            let is_known = matches!(base, "" | "md5" | "sha-256")
                && qop.as_ref().is_none_or(|qop| qop.split(',').any(|one| one.trim().eq_ignore_ascii_case("auth")));
            is_known.then_some(Self {
                user: user.to_string(),
                password: password.to_string(),
                realm: get("realm").unwrap_or_default(),
                nonce: get("nonce")?,
                opaque: get("opaque"),
                is_sha: base == "sha-256",
                is_session: kind.ends_with("-sess"),
                algorithm,
                has_qop: qop.is_some(),
                count: 0,
            })
        });
        known.max_by_key(|digest| digest.is_sha)
    }

    /// 번호표만 새로 받는다. 비밀번호가 틀렸다는 말이면 `false`
    pub fn renew(&mut self, offers: &[&str]) -> bool {
        let Some(fresh) = Self::read(offers, &self.user, &self.password) else { return false };
        // 방금 받은 번호표로도 안 되면 비밀번호가 틀린 것이다.
        let is_stale = fresh.nonce != self.nonce && self.count > 1
            || offers.iter().any(|offer| offer.to_ascii_lowercase().replace(['"', ' '], "").contains("stale=true"));
        if is_stale {
            *self = fresh;
        }
        is_stale
    }

    fn hash(&self, text: &str) -> String {
        if self.is_sha {
            hex(&Sha256::digest(text))
        } else {
            hex(&Md5::digest(text))
        }
    }

    pub fn sign(&mut self, method: &str, uri: &str) -> String {
        let random = RandomState::new().hash_one(self.count);
        self.answer(method, uri, &format!("{random:016x}"))
    }

    fn answer(&mut self, method: &str, uri: &str, own: &str) -> String {
        self.count += 1;
        let mut secret = self.hash(&format!("{}:{}:{}", self.user, self.realm, self.password));
        if self.is_session {
            secret = self.hash(&format!("{secret}:{}:{own}", self.nonce));
        }
        let what = self.hash(&format!("{method}:{uri}"));
        let count = format!("{:08x}", self.count);
        let response = if self.has_qop {
            self.hash(&format!("{secret}:{}:{count}:{own}:auth:{what}", self.nonce))
        } else {
            self.hash(&format!("{secret}:{}:{what}", self.nonce))
        };
        let mut out = format!(
            r#"Digest username="{}", realm="{}", nonce="{}", uri="{uri}", response="{response}""#,
            quote(&self.user),
            quote(&self.realm),
            quote(&self.nonce)
        );
        if self.has_qop {
            let _ = write!(out, r#", qop=auth, nc={count}, cnonce="{own}""#);
        }
        if let Some(algorithm) = &self.algorithm {
            let _ = write!(out, ", algorithm={algorithm}");
        }
        if let Some(opaque) = &self.opaque {
            let _ = write!(out, r#", opaque="{}""#, quote(opaque));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 2617과 RFC 7616에 실린 보기
    #[test]
    fn answers_match_the_books() {
        let old = r#"Digest realm="testrealm@host.com", qop="auth,auth-int", nonce="dcd98b7102dd2f0e8b11d0f600bfb0c093", opaque="5ccc069c403ebaf9f0171e9517f40e41""#;
        let mut digest = Digest::read(&["Basic realm=\"x\"", old], "Mufasa", "Circle Of Life").unwrap();
        let said = digest.answer("GET", "/dir/index.html", "0a4f113b");
        assert!(said.contains(r#"response="6629fae49393a05397450978507c4ef1""#), "{said}");
        assert!(said.contains(r#"opaque="5ccc069c403ebaf9f0171e9517f40e41""#));

        let new = r#"Digest realm="http-auth@example.org", qop="auth, auth-int", algorithm=SHA-256, nonce="7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v", opaque="FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS""#;
        let mut digest = Digest::read(&[old, new], "Mufasa", "Circle of Life").unwrap();
        let said = digest.answer("GET", "/dir/index.html", "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ");
        let right = "753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1";
        assert!(said.contains(&format!(r#"response="{right}""#)), "{said}");
    }

    #[test]
    fn a_stale_ticket_is_renewed_but_a_wrong_password_is_not() {
        let mut digest = Digest::read(&[r#"Digest realm="a", nonce="1", qop="auth""#], "u", "p").unwrap();
        digest.sign("GET", "/");
        assert!(!digest.renew(&[r#"Digest realm="a", nonce="2", qop="auth""#]));
        assert!(digest.renew(&[r#"Digest realm="a", nonce="3", qop="auth", stale=TRUE"#]));
        assert!(digest.sign("GET", "/").contains(r#"nonce="3""#));
        assert!(Digest::read(&["Digest realm=\"a\", nonce=\"1\", algorithm=\"SHA-512\""], "u", "p").is_none());
        assert!(Digest::read(&["Negotiate"], "u", "p").is_none());
    }
}

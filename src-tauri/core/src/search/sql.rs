//! Windows의 검색 색인에 묻는 말. 색인은 문서마다 이름, 크기, 바뀐 때, 안의 글을 적어 둔 표처럼 물을 수 있다.

use crate::{model::Asked, paths};
use std::path::Path;

/// `most`개까지 주소(`file:C:/…`)를 묻는다. `root`가 없으면 색인이 아는 곳 전체다.
pub fn question(asked: &Asked, root: Option<&Path>, most: usize) -> String {
    let place = root.map(|root| paths::display(root).trim_end_matches('\\').replace('\\', "/")).unwrap_or_default();
    let mut all = vec![format!("scope='file:{}'", quoted(&place))];
    let name = asked.name.trim();
    if !name.is_empty() {
        all.push(format!("System.FileName LIKE '%{}%'", quoted(&literal(name))));
    }
    let inside = asked.inside.trim().replace('"', " ");
    if !inside.trim().is_empty() {
        all.push(format!("CONTAINS(System.Search.Contents, '\"{}*\"')", quoted(inside.trim())));
    }
    if let Some(kinds) = &asked.kinds {
        let folder = kinds.folders.then(|| "System.ItemType = 'Directory'".to_string());
        let exts = kinds.exts.iter().map(|ext| format!("System.FileExtension = '.{}'", quoted(ext)));
        let any: Vec<String> = folder.into_iter().chain(exts).collect();
        all.push(format!("({})", any.join(" OR ")));
    }
    let mut between = |field: &str, from: Option<String>, to: Option<String>| {
        all.extend(from.map(|from| format!("{field} >= {from}")));
        all.extend(to.map(|to| format!("{field} < {to}")));
    };
    if let Some(size) = asked.size {
        between("System.Size", size.from.map(|n| n.to_string()), size.to.map(|n| n.to_string()));
    }
    if let Some(time) = asked.modified {
        between("System.DateModified", time.from.map(moment), time.to.map(moment));
    }
    format!("SELECT TOP {most} System.ItemUrl FROM SystemIndex WHERE {}", all.join(" AND "))
}

fn quoted(text: &str) -> String {
    text.replace('\'', "''")
}

/// `LIKE`에서 다른 뜻으로 쓰는 글자를 그 글자 그대로 찾게 한다.
fn literal(text: &str) -> String {
    text.chars().fold(String::new(), |mut out, c| {
        match c {
            '%' | '_' | '[' => out.extend(['[', c, ']']),
            _ => out.push(c),
        }
        out
    })
}

/// 세계 표준시로 적은 때
fn moment(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let (days, clock) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // 3월 1일에서 시작하는 해로 세면 윤년의 하루가 늘 맨 끝에 온다.
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let rest = day - (365 * year + year / 4 - year / 100);
    let month = (5 * rest + 2) / 153;
    let date = rest - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    format!("'{year:04}-{month:02}-{date:02} {:02}:{:02}:{:02}'", clock / 3600, clock / 60 % 60, clock % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AskedKinds, Span};

    #[test]
    fn asks_for_everything_at_once() {
        let asked = Asked {
            name: "100%_[완료] '최종'".into(),
            inside: "계약 \"조건\"".into(),
            kinds: Some(AskedKinds { folders: true, exts: vec!["pdf".into()] }),
            size: Some(Span { from: Some(1024), to: None }),
            modified: Some(Span { from: Some(0), to: Some(1_798_416_000_000) }),
        };
        assert_eq!(
            question(&asked, None, 10),
            "SELECT TOP 10 System.ItemUrl FROM SystemIndex WHERE scope='file:' \
             AND System.FileName LIKE '%100[%][_][[]완료] ''최종''%' \
             AND CONTAINS(System.Search.Contents, '\"계약  조건*\"') \
             AND (System.ItemType = 'Directory' OR System.FileExtension = '.pdf') \
             AND System.Size >= 1024 \
             AND System.DateModified >= '1970-01-01 00:00:00' AND System.DateModified < '2026-12-28 00:00:00'"
        );
    }

    #[test]
    fn moments_are_written_in_universal_time() {
        assert_eq!(moment(951_782_399_999), "'2000-02-28 23:59:59'");
        assert_eq!(moment(951_782_400_000), "'2000-02-29 00:00:00'");
        assert_eq!(moment(1_709_251_200_000), "'2024-03-01 00:00:00'");
        assert_eq!(moment(-1000), "'1969-12-31 23:59:59'");
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_is_written_as_an_address() {
        let asked = question(&Asked::default(), Some(Path::new(r"D:\내 문서\")), 1);
        assert!(asked.ends_with("WHERE scope='file:D:/내 문서'"), "{asked}");
    }
}

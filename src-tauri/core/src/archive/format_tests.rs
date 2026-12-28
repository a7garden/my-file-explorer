//! zip이 아닌 압축 파일. 어느 형식이든 zip과 똑같이 보이고 똑같이 풀려야 한다.

use super::{
    samples::{alz, egg, every, rar, rar_parts, seven_z, time, How, Item},
    tests::{names, read, Lab},
    *,
};

const TREE: [Item; 7] = [
    ("자료/", b""),
    ("자료/견적서.txt", "3,000원".as_bytes()),
    ("자료/안/", b""),
    ("자료/안/메모.txt", "잊지 말 것".as_bytes()),
    ("자료/안/표.csv", b"1,2,3"),
    ("자료/끝.txt", "끝".as_bytes()),
    ("자료/빈 파일.txt", b""),
];

fn texts(items: &[Item]) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<_> = items.iter().map(|(name, data)| (name.to_string(), data.to_vec())).collect();
    all.sort();
    all
}

/// 하나씩 풀어 이름과 내용을 모은다.
fn unpacked<'a>(
    package: &mut Package,
    entries: impl Iterator<Item = &'a Entry>,
    key: Option<&Key>,
) -> Vec<(String, Vec<u8>)> {
    let name = |entry: &Entry| entry.parts.join("/") + if entry.is_dir { "/" } else { "" };
    let mut all: Vec<_> = entries.map(|entry| (name(entry), read(package, entry, key).unwrap())).collect();
    all.sort();
    all
}

#[test]
fn every_format_holds_the_same_things() {
    let lab = Lab::new();
    for (name, bytes) in every(&TREE) {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!(contents.top(), Some(Top::Folder("자료")), "{name}");
        assert_eq!((contents.files(), contents.links, contents.refused.len()), (5, 0, 0), "{name}");
        assert!(contents.entries.iter().all(|entry| !entry.is_locked && entry.modified == Some(time())), "{name}");
        assert_eq!(unpacked(&mut package, contents.entries.iter(), None), texts(&TREE), "{name}");
        // 거꾸로 풀어도, 가운데 하나만 풀어도 같다.
        assert_eq!(unpacked(&mut package, contents.entries.iter().rev(), None), texts(&TREE), "{name}");
        let one = contents.entries.iter().find(|entry| entry.parts.ends_with(&["표.csv".into()])).unwrap();
        package.expect([one].into_iter());
        assert_eq!(read(&mut package, one, None).unwrap(), b"1,2,3", "{name}");
    }
}

#[test]
fn big_files_come_out_whole() {
    let lab = Lab::new();
    // 한 번에 건네는 양보다 크고, 서로 다른 것
    let of =
        |seed: u32| -> Vec<u8> { (0..90_000u32).flat_map(|n| (n.wrapping_mul(seed) >> 7).to_le_bytes()).collect() };
    let (one, two) = (of(2_654_435_761), of(40_503));
    let items: [Item; 3] = [("일/하나.bin", &one), ("일/둘.bin", &two), ("일/셋.txt", b"3")];
    for (name, bytes) in every(&items) {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        for entry in &contents.entries {
            // 받다가 그만두어도 다음 것이 온전하다.
            let mut some = Vec::new();
            let stopped = package.unpack(entry, None, &mut some, &mut |_| false).unwrap_err();
            assert_eq!(stopped.code, ErrorCode::Cancelled, "{name}");
        }
        assert!(unpacked(&mut package, contents.entries.iter(), None) == texts(&items), "{name}");
    }
}

#[test]
fn locked_ones_open_only_with_their_password() {
    let lab = Lab::new();
    let secrets = |all: &[&str]| all.iter().map(|text| Secret::new(*text)).collect::<Vec<_>>();
    for is_solid in [false, true] {
        for hides_names in [false, true] {
            let how = How { is_solid, password: Some("비밀 1!"), hides_names };
            for (name, bytes) in [("잠긴 것.7z", seven_z(&TREE, how)), ("잠긴 것.rar", rar(&TREE, how))] {
                let path = lab.put(name, bytes);
                if hides_names {
                    let code = |all: &[&str]| Package::open(&path, &secrets(all)).err().unwrap();
                    assert_eq!(code(&[]).code, ErrorCode::Locked, "{name} {how:?}");
                    assert_eq!(code(&["틀린 것"]).code, ErrorCode::Locked, "{name} {how:?}");
                    assert_ne!(code(&[]).message, code(&["틀린 것"]).message);
                }
                let known = secrets(if hides_names { &["틀린 것", "비밀 1!"] } else { &[] });
                let (mut package, contents) = Package::open(&path, &known).unwrap();
                assert!(contents.entries.iter().any(|entry| entry.is_locked), "{name} {how:?}");
                if !hides_names {
                    for wrong in [&[][..], &["틀린 것", "비밀 1"]] {
                        let error = package.unlock(&contents, &secrets(wrong)).unwrap_err();
                        assert_eq!(error.code, ErrorCode::Locked, "{name} {how:?}");
                    }
                }
                let key = package.unlock(&contents, &secrets(&["틀린 것", "비밀 1!"])).unwrap();
                assert_eq!(
                    unpacked(&mut package, contents.entries.iter(), key.as_ref()),
                    texts(&TREE),
                    "{name} {how:?}"
                );
            }
        }
    }
}

#[test]
fn a_rar_in_parts_opens_from_any_of_them() {
    let lab = Lab::new();
    // 눌러도 작아지지 않는 것
    let mut seed = 1u32;
    let mut next = || {
        for (by, is_left) in [(13, true), (17, false), (5, true)] {
            seed ^= if is_left { seed << by } else { seed >> by };
        }
        seed.to_le_bytes()
    };
    let noise: Vec<u8> = (0..60_000).flat_map(|_| next()).collect();
    let items: [Item; 3] = [("일/앞.txt", b"1"), ("일/큰 것.bin", &noise), ("일/뒤.txt", b"2")];
    let parts = rar_parts(&items, How::default(), 100_000);
    assert!(parts.len() > 2);
    let paths: Vec<_> =
        parts.iter().enumerate().map(|(at, part)| lab.put(&format!("일.part{}.rar", at + 1), part)).collect();
    for path in [&paths[0], &paths[1], &paths[parts.len() - 1]] {
        let (mut package, contents) = Package::open(path, &[]).unwrap();
        assert!(unpacked(&mut package, contents.entries.iter(), None) == texts(&items));
    }
    // 가운데 하나가 없으면 풀기 전에 알린다.
    std::fs::remove_file(&paths[1]).unwrap();
    let error = Package::open(&paths[0], &[]).err().unwrap();
    assert_eq!((error.code, error.path), (ErrorCode::NotFound, Some(crate::paths::display(&paths[0]))));
}

#[test]
fn nothing_escapes_from_any_format() {
    let lab = Lab::new();
    let items: [Item; 3] = [("../밖.txt", b"x"), ("안/../../밖.txt", b"x"), ("안/a.txt", b"x")];
    // rar를 만드는 라이브러리는 이런 이름을 받지 않는다.
    let samples = [("밖.7z", seven_z(&items, How::default())), ("밖.alz", alz(&items)), ("밖.egg", egg(&items, false))];
    for (name, bytes) in samples {
        let (_, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!(names(&contents), ["안/a.txt"], "{name}");
        assert_eq!(contents.refused.len(), 2, "{name}");
    }
}

/// 한 바이트씩 망가뜨려도 멈추거나 꺼지지 않고, 적힌 크기보다 많이 나오지 않는다.
#[test]
fn damaged_ones_never_hang_or_crash() {
    let lab = Lab::new();
    let items: [Item; 3] = [("일/a.txt", b"one and one"), ("일/b.txt", b"two two two"), ("일/", b"")];
    let solid = How { is_solid: true, ..How::default() };
    let samples =
        [seven_z(&items, solid), rar(&items, solid), rar(&items, How::default()), alz(&items), egg(&items, true)];
    let look = |name: String, bytes: &[u8]| {
        let Ok((mut package, contents)) = Package::open(&lab.put(&name, bytes), &[]) else { return };
        for entry in &contents.entries {
            assert!(!entry.parts.iter().any(|part| part == ".." || part.contains(['/', '\\', ':'])));
            let mut out = Vec::new();
            let done = package.unpack(entry, None, &mut out, &mut |_| true);
            assert!(out.len() as u64 <= entry.size);
            assert!(done.is_err() || out.len() as u64 == entry.size);
        }
    };
    let look = &look;
    std::thread::scope(|scope| {
        for (nth, whole) in samples.iter().enumerate() {
            for value in [0, 0x7F, 0xFF] {
                scope.spawn(move || {
                    for at in 0..whole.len() {
                        let mut broken = whole.clone();
                        broken[at] = value;
                        look(format!("망가진 것 {nth} {value}"), &broken);
                    }
                });
            }
            scope.spawn(move || (0..whole.len()).for_each(|length| look(format!("잘린 것 {nth}"), &whole[..length])));
        }
    });
}

#[test]
fn a_damaged_one_says_so() {
    let lab = Lab::new();
    let items: [Item; 2] = [("하나.txt", "처음 것".as_bytes()), ("둘.txt", "다음 것".as_bytes())];
    for (name, mut bytes) in [("일.alz", alz(&items)), ("일.egg", egg(&items, false))] {
        let at = bytes.windows(9).position(|part| part == &"다음 것".as_bytes()[..9]).unwrap();
        bytes[at] ^= 0x55;
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!(read(&mut package, &contents.entries[0], None).unwrap(), "처음 것".as_bytes(), "{name}");
        assert_eq!(read(&mut package, &contents.entries[1], None).unwrap_err().message, damaged().message, "{name}");
    }
    // 이름이 zip이어도 안에 적힌 대로 읽는다.
    let (_, contents) = Package::open(&lab.put("이름만.zip", alz(&items)), &[]).unwrap();
    assert_eq!(names(&contents), ["하나.txt", "둘.txt"]);
}

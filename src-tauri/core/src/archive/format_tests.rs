//! zip이 아닌 압축 파일. 어느 형식이든 zip과 똑같이 보이고 똑같이 풀려야 한다.

use super::{
    samples::{
        alz, bz2, egg, every, gz, rar, rar_parts, sealed, seven_z, spanned, tar, tar_head, tar_item, time, xz, How,
        Item,
    },
    tests::{names, raw, read, zip_of, Lab},
    *,
};
use unicode_normalization::UnicodeNormalization;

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

/// 눌러도 작아지지 않는 것
fn noise(size: usize) -> Vec<u8> {
    let mut seed = 1u32;
    let mut next = || {
        for (by, is_left) in [(13, true), (17, false), (5, true)] {
            seed ^= if is_left { seed << by } else { seed >> by };
        }
        seed.to_le_bytes()
    };
    (0..size / 4).flat_map(|_| next()).collect()
}

#[test]
fn a_damaged_file_in_a_rar_in_parts_does_not_stop_the_others() {
    let lab = Lab::new();
    let noise = noise(240_000);
    let items: [Item; 4] = [("일/앞.txt", b"1"), ("일/큰 것.bin", &noise), ("일/뒤.txt", b"2"), ("일/끝.txt", b"3")];
    let mut parts = rar_parts(&items, How::default(), 100_000);
    parts[1][50_000] ^= 0x55;
    let paths: Vec<_> =
        parts.iter().enumerate().map(|(at, part)| lab.put(&format!("일.part{}.rar", at + 1), part)).collect();
    let (mut package, contents) = Package::open(&paths[0], &[]).unwrap();
    let mut got = |name: &str| {
        let entry = contents.entries.iter().find(|entry| entry.parts.ends_with(&[name.into()])).unwrap();
        read(&mut package, entry, None).map_err(|error| error.message)
    };
    assert_eq!(got("앞.txt").unwrap(), b"1");
    assert_eq!(got("큰 것.bin").unwrap_err(), damaged().message);
    assert_eq!(got("뒤.txt").unwrap(), b"2");
    assert_eq!(got("끝.txt").unwrap(), b"3");
}

#[test]
fn a_damaged_one_is_not_asked_for_a_password() {
    let lab = Lab::new();
    let how = How { is_solid: true, ..How::default() };
    let known = [Secret::new("전에 쓴 것"), Secret::new("비밀 1!")];
    for (name, bytes) in [("일.7z", seven_z(&TREE, how)), ("일.egg", egg(&TREE, true))] {
        let path = lab.put(name, &bytes[..bytes.len() - 20]);
        for secrets in [&[][..], &known] {
            let error = Package::open(&path, secrets).err().unwrap();
            assert_eq!((error.code, error.message), (damaged().code, damaged().message), "{name}");
        }
    }
}

/// 이어 붙여 누른 것에서 뒤의 것만 풀 때는 앞의 것을 한참 푼다. 그동안에도 그만둘 수 있다.
#[test]
fn what_comes_first_can_be_given_up() {
    let lab = Lab::new();
    // 조금만 눌리는 것이 푸는 데 가장 오래 걸린다.
    let big: Vec<u8> = noise(3_000_000).iter().map(|byte| byte & 0x1F).collect();
    let items: [Item; 2] = [("앞.bin", &big), ("뒤.txt", b"2")];
    let path = lab.put("일.7z", seven_z(&items, How { is_solid: true, ..How::default() }));
    let (mut package, contents) = Package::open(&path, &[]).unwrap();
    package.expect(contents.entries[1..].iter());
    let mut out = Vec::new();
    let error = package.unpack(&contents.entries[1], None, &mut out, &mut |_| false).unwrap_err();
    assert_eq!(error.code, ErrorCode::Cancelled);
    // 그만둔 다음에 다시 풀어도 온전하다.
    assert_eq!(read(&mut package, &contents.entries[1], None).unwrap(), b"2");
}

#[test]
fn a_rar_in_parts_opens_from_any_of_them() {
    let lab = Lab::new();
    let noise = noise(240_000);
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
    assert_eq!((error.message.as_str(), error.path), (MISSING, Some(paths::display(&paths[0]))));
}

const MISSING: &str = "나눈 압축 파일 가운데 없는 것이 있습니다";

/// 이름과 내용
type Part = (String, Vec<u8>);

/// 나눈 것을 만들어 놓고, 어느 것으로 열어도 모두 나오는지 본다. 하나라도 없으면 풀기 전에 알려야 한다.
fn check_parts(parts: &[Part], items: &[Item]) {
    assert!(parts.len() > 2);
    let lab = Lab::new();
    let paths: Vec<_> = parts.iter().map(|(name, data)| lab.put(name, data)).collect();
    for path in &paths {
        let (mut package, contents) = Package::open(path, &[]).unwrap();
        assert!(unpacked(&mut package, contents.entries.iter(), None) == texts(items), "{path:?}");
        package.reopen().unwrap();
        assert!(unpacked(&mut package, contents.entries.iter().rev(), None) == texts(items), "{path:?}");
        assert_eq!(crate::preview::archive::list(path, &[], &|| false).unwrap().files as usize, items.len());
    }
    for (lost, (_, data)) in paths.iter().zip(parts) {
        std::fs::remove_file(lost).unwrap();
        for path in paths.iter().filter(|path| *path != lost) {
            let error = Package::open(path, &[]).err().unwrap();
            assert_eq!((error.message.as_str(), error.path), (MISSING, Some(paths::display(path))), "{lost:?}");
        }
        std::fs::write(lost, data).unwrap();
    }
}

#[test]
fn a_file_cut_into_pieces_opens_from_any_of_them() {
    let noise = noise(60_000);
    let items: [Item; 3] = [("일/앞.txt", b"1"), ("일/큰 것.bin", &noise), ("일/뒤.txt", b"2")];
    let zip = zip_of(&items.map(|(name, data)| raw(name, data)));
    for (name, bytes) in [
        ("일.zip", zip),
        ("일.7z", seven_z(&items, How { is_solid: true, ..How::default() })),
        ("일.tar", tar(&items)),
        ("일.tar.gz", gz(&tar(&items))),
        ("일.txz", xz(&tar(&items))),
    ] {
        let of = |(at, part): (usize, &[u8])| (format!("{name}.{:03}", at + 1), part.to_vec());
        check_parts(&bytes.chunks(25_000).enumerate().map(of).collect::<Vec<_>>(), &items);
    }
}

/// 뒤가 잘린 zip의 끝에는, 안에 든 다른 zip의 목록이 남아 있기도 하다. 그것을 이 zip의 목록으로 알면 그 하나만 든 것처럼 보인다.
#[test]
fn a_cut_zip_is_not_taken_for_the_one_inside_it() {
    let lab = Lab::new();
    let inner = zip_of(&[raw("word/document.xml", "글")]);
    let empty = zip_of(&[]);
    let whole = zip_of(&[raw("빈 것.zip", &empty), raw("보고서.docx", &inner), raw("사진.jpg", vec![1; 5000])]);
    let seen = |name: &str, bytes: &[u8]| {
        let path = lab.put(name, bytes);
        let opened = Package::open(&path, &[]).map(|(_, contents)| names(&contents)).map_err(|error| error.message);
        let listed = crate::preview::archive::list(&path, &[], &|| false).map_err(|error| error.message);
        let listed = listed.map(|archive| archive.entries.into_iter().map(|entry| entry.path).collect::<Vec<_>>());
        assert_eq!(opened, listed, "{name}");
        opened
    };
    let of = |inner: &[u8]| whole.windows(inner.len()).position(|part| part == inner).unwrap() + inner.len();
    for end in [of(&empty), of(&empty) + 10, of(&inner), of(&inner) + 2000] {
        assert_eq!(seen("자료.zip", &whole[..end]), Err(damaged().message), "{end}");
        assert_eq!(seen("자료.zip.001", &whole[..end]), Err(MISSING.into()), "{end}");
    }
    // 앞에 다른 것이 붙은 것은 잘린 것이 아니다. 스스로 풀리는 압축 파일이 그렇다.
    let all = Ok(["빈 것.zip", "보고서.docx", "사진.jpg"].map(String::from).to_vec());
    assert_eq!(seen("자료.zip", &whole), all);
    assert_eq!(seen("자료.exe", &[b"MZ program", &whole[..]].concat()), all);
}

/// 다음 것이 시작하는 자리에서 잘라 놓았으면, 뒤의 조각이 없어도 앞의 것만은 온전해 보인다.
#[test]
fn a_tar_cut_between_its_files_still_needs_the_other_pieces() {
    let lab = Lab::new();
    let whole = tar(&[("a", b"1"), ("b", b"2"), ("c", b"3"), ("d", b"4")]);
    let paths: Vec<_> =
        whole.chunks(2048).enumerate().map(|(at, part)| lab.put(&format!("일.tar.{:03}", at + 1), part)).collect();
    assert_eq!(names(&Package::open(&paths[0], &[]).unwrap().1), ["a", "b", "c", "d"]);
    for path in paths[1..].iter().rev() {
        std::fs::remove_file(path).unwrap();
        assert_eq!(Package::open(&paths[0], &[]).err().unwrap().message, MISSING);
    }
}

#[test]
fn a_zip_that_split_itself_opens_from_any_of_them() {
    let noise = noise(60_000);
    let items: [Item; 4] = [("일/앞.txt", b"1"), ("일/큰 것.bin", &noise), ("일/뒤.txt", b"2"), ("일/끝.txt", b"3")];
    let zip = zip_of(&items.map(|(name, data)| raw(name, data)));
    // 파일의 가운데, 앞머리의 바로 앞, 목록의 가운데에서 자른다.
    let list = zip.windows(4).position(|part| part == b"PK\x01\x02").unwrap() + 4;
    for cuts in [&[20_000, 40_000][..], &[30_000, list], &[10_000, list + 70], &[50, 100, 50_000, list - 10]] {
        for is_wide in [false, true] {
            let parts = spanned(&zip, cuts, is_wide);
            let last = parts.len();
            let of = |(at, part): (usize, Vec<u8>)| {
                (if at + 1 == last { "일.zip".to_string() } else { format!("일.z{:02}", at + 1) }, part)
            };
            check_parts(&parts.into_iter().enumerate().map(of).collect::<Vec<_>>(), &items);
        }
    }
}

/// 나눈 zip의 목록은 손으로 고쳐 적으므로, 무엇이 적혀 있든 멈추거나 꺼지지 않아야 한다.
#[test]
fn a_damaged_list_of_a_split_zip_never_hangs_or_crashes() {
    let lab = Lab::new();
    let zip = zip_of(&[raw("a.txt", "one and one"), raw("b.txt", "two two two")]);
    for is_wide in [false, true] {
        let parts = spanned(&zip, &[60], is_wide);
        lab.put("일.z01", &parts[0]);
        for at in 0..parts[1].len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut broken = parts[1].clone();
                broken[at] = value;
                let Ok((mut package, contents)) = Package::open(&lab.put("일.zip", &broken), &[]) else { continue };
                for entry in &contents.entries {
                    let mut out = Vec::new();
                    let done = package.unpack(entry, None, &mut out, &mut |_| true);
                    assert!(out.len() as u64 <= entry.size && (done.is_err() || out.len() as u64 == entry.size));
                }
            }
        }
    }
}

/// 앞머리에 적은 것과 내용으로 tar를 만든다.
fn tar_of(items: &[([u8; 512], &[u8])]) -> Vec<u8> {
    [items.iter().flat_map(|(head, data)| tar_item(*head, data)).collect(), vec![0; 1024]].concat()
}

/// pax가 적는 한 줄. 앞의 길이에는 길이를 적은 글자까지 들어간다.
fn note(key: &str, value: &[u8]) -> Vec<u8> {
    let rest = [b" ", key.as_bytes(), b"=", value, b"\n"].concat();
    let length = (1..).find(|length: &usize| length.to_string().len() + rest.len() == *length).unwrap();
    [length.to_string().as_bytes(), &rest].concat()
}

#[test]
fn a_tar_tells_long_names_and_big_sizes_in_many_ways() {
    let lab = Lab::new();
    let long = format!("{}/긴 이름.txt", "아주 긴 폴더".repeat(12));
    let other = format!("{}/긴 이름.txt", "다른 긴 폴더".repeat(12));
    let mut old = tar_head("긴 이름.txt".as_bytes(), 1, b'0');
    let above = "앞의 폴더/안".as_bytes();
    old[345..345 + above.len()].copy_from_slice(above);
    let pax = [note("mtime", b"1714713200.25"), note("path", other.as_bytes()), note("size", b"3")].concat();
    let all = note("comment", b"0123456789");
    let bytes = tar_of(&[
        (tar_head(b"pax_global_header", all.len() as u64, b'g'), &all),
        (sealed(old), b"1"),
        (tar_head(b"././@LongLink", long.len() as u64 + 1, b'L'), &[long.as_bytes(), b"\0"].concat()),
        (tar_head(b"cut", 2, b'0'), b"22"),
        (tar_head(b"PaxHeaders/x", pax.len() as u64, b'x'), &pax),
        (tar_head(b"cut", 0, b'0'), b"333"),
        (tar_head(b"v7/", 0, 0), b""),
        // 8GB가 넘으면 여덟 가지 숫자로는 다 적지 못한다. 여기서는 내용이 모자라서 이것만 풀리지 않는다.
        (tar_head(b"big.mov", 9 << 30, b'0'), b"x"),
    ]);
    let (mut package, contents) = Package::open(&lab.put("일.tar", &bytes), &[]).unwrap();
    assert_eq!(names(&contents), ["앞의 폴더/안/긴 이름.txt", &long, &other, "v7/", "big.mov"]);
    let sizes: Vec<_> = contents.entries.iter().map(|entry| entry.size).collect();
    assert_eq!(sizes, [1, 2, 3, 0, 9 << 30]);
    let exact = SystemTime::UNIX_EPOCH + Duration::from_millis(1_714_713_200_250);
    assert_eq!([1, 2].map(|at| contents.entries[at].modified), [Some(time()), Some(exact)]);
    let read = |package: &mut Package, at: usize| read(package, &contents.entries[at], None);
    assert_eq!([0, 1, 2].map(|at| read(&mut package, at).unwrap()), [&b"1"[..], b"22", b"333"]);
    assert_eq!(read(&mut package, 4).unwrap_err().message, damaged().message);
    assert_eq!(contents.refused.len(), 1);
}

#[test]
fn names_in_a_tar_are_read_whoever_wrote_them() {
    let lab = Lab::new();
    let old = |name: &str| encoding_rs::EUC_KR.encode(name).0.into_owned();
    let wanted = ["사진/바다.jpg", "똠방각하.hwp"];
    let by_mac = wanted.map(|name| name.nfd().collect::<String>().into_bytes());
    for (raws, wanted) in [
        (wanted.map(old), wanted),
        (by_mac, wanted),
        (wanted.map(|name| name.as_bytes().to_vec()), wanted),
        ([b"./a?.txt".to_vec(), b"C:\\con\\b.txt".to_vec()], ["a_.txt", "_con/b.txt"]),
        (["Übersicht.pdf".into(), "a.txt".into()], ["Übersicht.pdf", "a.txt"]),
    ] {
        let heads = raws.each_ref().map(|name| (tar_head(name, 1, b'0'), &b"1"[..]));
        let (_, contents) = Package::open(&lab.put("일.tgz", gz(&tar_of(&heads))), &[]).unwrap();
        assert_eq!(names(&contents), wanted);
    }
}

#[test]
fn what_a_tar_only_points_at_is_left_out() {
    let lab = Lab::new();
    let sparse = note("GNU.sparse.major", b"1");
    let mut old_sparse = tar_head("옛 빈 곳.img".as_bytes(), 2, b'S');
    old_sparse[482] = 1;
    let bytes = tar_of(&[
        (tar_head(b"a.txt", 1, b'0'), b"1"),
        (tar_head(b"link", 0, b'2'), b""),
        // 내용이 없는데도 가리키는 파일의 크기를 적어 두었다.
        (tar_head("같은 것.txt".as_bytes(), 700, b'1'), b""),
        (tar_head(b"dev/null", 0, b'3'), b""),
        (tar_head(b"label", 0, b'V'), b""),
        (tar_head(b"x", sparse.len() as u64, b'x'), &sparse),
        (tar_head("빈 곳.img".as_bytes(), 3, b'0'), b"123"),
        // 뒤에 빈 곳을 적은 칸이 더 이어진다.
        (sealed(old_sparse), &[&[0; 512][..], b"45"].concat()),
        (tar_head(b"b.txt", 1, b'0'), b"2"),
    ]);
    for (name, bytes) in [("일.tar", bytes.clone()), ("일.tar.bz2", bz2(&bytes))] {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!((names(&contents), contents.links), (vec!["a.txt".to_string(), "b.txt".into()], 1), "{name}");
        let refused: Vec<_> = contents.refused.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(refused, ["같은 것.txt", "dev/null", "빈 곳.img", "옛 빈 곳.img"], "{name}");
        assert_eq!(read(&mut package, &contents.entries[1], None).unwrap(), b"2", "{name}");
    }
}

#[test]
fn one_pressed_file_becomes_that_file() {
    let lab = Lab::new();
    let text = "가나다라\n".repeat(50_000).into_bytes();
    // 나누어 눌러 이어 붙인 것도, 테이프에 맞추느라 뒤를 채운 것도 하나다.
    let (front, back) = text.split_at(70_001);
    for (name, bytes, wanted) in [
        ("기록.txt.gz", gz(&text), "기록.txt"),
        ("기록.txt.gz", [gz(front), gz(back), vec![0; 700]].concat(), "기록.txt"),
        ("기록.bz2", [bz2(front), bz2(back)].concat(), "기록"),
        ("기록.SQL.XZ", [xz(front), xz(back)].concat(), "기록.SQL"),
        // 이름과 달리 tar가 들어 있지 않다.
        ("기록.tgz", gz(&text), "기록.tar"),
    ] {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!(contents.top(), Some(Top::File(wanted)), "{name}");
        assert_eq!(contents.size(), text.len() as u64, "{name}");
        assert!(read(&mut package, &contents.entries[0], None).unwrap() == text, "{name}");
    }
    let empty = [("빈 것.txt.gz", gz(b""), 1), ("빈 것.tar.gz", gz(&tar(&[])), 0), ("빈 것.tar", tar(&[]), 0)];
    for (name, bytes, count) in empty {
        let (_, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!((contents.entries.len(), contents.refused.len()), (count, 0), "{name}");
    }
}

/// 어디에서 잘렸든, 남은 것이 전부인 것처럼 보이면 안 된다. 끝에 붙는 표시만 없는 것은 온전하다.
#[test]
fn what_is_cut_off_is_told_wherever_it_is_cut() {
    let lab = Lab::new();
    let items: [Item; 3] = [("일/앞.txt", b"11"), ("일/가운데.txt", b"2"), ("일/뒤.txt", b"33")];
    let zip = ("묶음.zip", zip_of(&items.map(|(name, data)| raw(name, data))));
    // 그대로 둔 tar는 다음 것의 바로 앞에서 잘리면 알 수 없다.
    for (name, bytes) in every(&items).into_iter().chain([zip]).filter(|(name, _)| !name.ends_with(".tar")) {
        for end in 0..bytes.len() {
            let Ok((_, contents)) = Package::open(&lab.put(name, &bytes[..end]), &[]) else { continue };
            let told = !contents.refused.is_empty() || contents.entries.len() == items.len();
            assert!(told, "{name}의 앞 {end}바이트에 {:?}만 든 것처럼 보인다", names(&contents));
        }
    }
}

/// 앞의 것은 풀 수 있으므로, 잘린 것을 알리고 그것만이라도 꺼내게 한다.
#[test]
fn a_cut_alz_or_rar_gives_what_comes_before() {
    let lab = Lab::new();
    let noise = noise(3000);
    let items: [Item; 3] = [("일/앞.txt", b"11"), ("일/큰 것.bin", &noise), ("일/뒤.txt", b"33")];
    for (name, bytes) in [("일.alz", alz(&items)), ("일.rar", rar(&items, How::default()))] {
        let path = lab.put(name, &bytes[..bytes.len() / 2]);
        let (mut package, contents) = Package::open(&path, &[]).unwrap();
        assert_eq!(contents.refused.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["뒷부분"], "{name}");
        assert_eq!(read(&mut package, &contents.entries[0], None).unwrap(), b"11", "{name}");
    }
}

/// tar는 고친 파일을 뒤에 덧붙이기도 한다. 풀면 나중 것만 남는다.
#[test]
fn what_was_added_to_a_tar_later_takes_the_place_of_the_old_one() {
    let lab = Lab::new();
    let link = (tar_head(b"b.txt", 0, b'2'), &b""[..]);
    let file = |name: &str, data: &'static [u8]| (tar_head(name.as_bytes(), data.len() as u64, b'0'), data);
    let bytes =
        tar_of(&[file("a.txt", b"old"), link, file("B.txt", b"B"), file("a.txt", b"newer"), file("b.txt", b"b"), link]);
    for (name, bytes) in [("일.tar", bytes.clone()), ("일.tgz", gz(&bytes))] {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        let all = ["B.txt", "a.txt", "b.txt"].map(String::from);
        assert_eq!((names(&contents), contents.links), (all.to_vec(), 1), "{name}");
        let texts: Vec<_> = contents.entries.iter().map(|entry| read(&mut package, entry, None).unwrap()).collect();
        assert_eq!(texts, [&b"B"[..], b"newer", b"b"], "{name}");
    }
}

/// tar는 맨 앞에 첫 파일의 이름이 온다. 그것이 다른 압축 파일의 표시처럼 보일 수도 있다.
#[test]
fn a_tar_is_a_tar_whatever_its_first_file_is_called() {
    let lab = Lab::new();
    for name in ["PKGBUILD", "PK", "EGGA.txt", "RE~^", "BZh91AY&SY"] {
        let (mut package, contents) = Package::open(&lab.put("일.tar", tar(&[(name, b"1")])), &[]).unwrap();
        assert_eq!(names(&contents), [name]);
        assert_eq!(read(&mut package, &contents.entries[0], None).unwrap(), b"1");
    }
}

/// 폴더와 링크에는 내용이 없는데도 크기를 적어 두는 프로그램이 있다.
#[test]
fn a_folder_in_a_tar_has_nothing_in_it_whatever_size_it_tells() {
    let lab = Lab::new();
    let bytes = tar_of(&[
        (tar_head("일/".as_bytes(), 4096, b'5'), b""),
        (tar_head("일/바로 가는 곳".as_bytes(), 7, b'2'), b""),
        (tar_head("일/a.txt".as_bytes(), 1, b'0'), b"1"),
    ]);
    let (mut package, contents) = Package::open(&lab.put("일.tar", bytes), &[]).unwrap();
    assert_eq!(
        (names(&contents), contents.links, contents.refused.len()),
        (vec!["일/".into(), "일/a.txt".into()], 1, 0)
    );
    assert_eq!(read(&mut package, &contents.entries[1], None).unwrap(), b"1");
}

#[test]
fn a_damaged_tar_gives_what_comes_before() {
    let lab = Lab::new();
    let noise = noise(90_000);
    let items: [Item; 4] = [("일/앞.txt", b"1"), ("일/큰 것.bin", &noise), ("일/또.bin", &noise), ("일/뒤.txt", b"2")];
    let whole = tar(&items);
    let mut bad_head = whole.clone();
    // 세 번째 것의 앞머리
    bad_head[2 * 512 + 512 + 90_112 + 3] ^= 0x55;
    let cut = |bytes: Vec<u8>, at: usize| bytes[..at].to_vec();
    for (name, bytes, count) in [
        ("일.tar", bad_head.clone(), 2),
        ("일.tar.gz", gz(&bad_head), 2),
        ("일.tar", cut(whole.clone(), 100_000), 3),
        ("일.tar.gz", cut(gz(&whole), 100_000), 3),
    ] {
        let (mut package, contents) = Package::open(&lab.put(name, bytes), &[]).unwrap();
        assert_eq!((contents.entries.len(), contents.refused.len()), (count, 1), "{name}");
        assert_eq!(contents.refused[0].1.message, "여기부터 손상되어 읽을 수 없습니다", "{name}");
        assert!(read(&mut package, &contents.entries[1], None).unwrap() == noise, "{name}");
        if let Some(entry) = contents.entries.get(2) {
            assert_eq!(read(&mut package, entry, None).unwrap_err().message, damaged().message, "{name}");
        }
    }
    // 다 풀리지만 맞는지 견주어 볼 값이 다르다.
    let mut odd = gz(&whole);
    let at = odd.len() - 8;
    odd[at] ^= 0x55;
    let (_, contents) = Package::open(&lab.put("일.tgz", odd), &[]).unwrap();
    assert_eq!((contents.entries.len(), contents.refused[0].0.as_str()), (4, "일.tgz"));
    // 처음부터 읽을 수 없으면 열지 않는다. 하나만 누른 것도 그렇다.
    for (name, bytes) in [("일.tar.gz", cut(gz(&whole), 30)), ("일.txt.gz", cut(gz(&noise), 50_000))] {
        let error = Package::open(&lab.put(name, bytes), &[]).err().unwrap();
        assert_eq!(error.message, damaged().message, "{name}");
    }
}

/// 더한 값까지 맞게 꾸민 앞머리에 무엇이 적혀 있든 멈추거나 꺼지지 않는다.
#[test]
fn a_strange_tar_never_hangs_or_crashes() {
    let lab = Lab::new();
    // 이름, 크기, 날짜, 종류, 형식, 앞의 폴더, 이어진다는 표시
    let spots = || [0, 99, 100].into_iter().chain(122..150).chain([156, 157, 257, 262, 263, 345, 482, 504]);
    for kind in *b"0xLS" {
        for at in spots() {
            for value in [0, b'7', b' ', 0xFF] {
                let mut head = tar_head("일/a.txt".as_bytes(), 11, kind);
                head[at] = value;
                let bytes = tar_of(&[(sealed(head), b"one and one"), (tar_head(b"b.txt", 1, b'0'), b"2")]);
                let Ok((mut package, contents)) = Package::open(&lab.put("일.tar", bytes), &[]) else { continue };
                for entry in &contents.entries {
                    let mut out = Vec::new();
                    let done = package.unpack(entry, None, &mut out, &mut |_| true);
                    assert!(out.len() as u64 <= entry.size && (done.is_err() || out.len() as u64 == entry.size));
                }
            }
        }
    }
}

#[test]
fn a_pressed_tar_is_read_once_and_can_be_given_up() {
    let lab = Lab::new();
    let noise = noise(600_000);
    let bytes = gz(&tar(&[("일/앞.txt", b"1"), ("일/큰 것.bin", &noise)]));
    let path = lab.put("일.tar.gz", &bytes);
    assert!(is_unread(&path));
    let error = Package::open_until(&path, &[], &|| true).err().unwrap();
    assert_eq!((error.code, is_unread(&path)), (ErrorCode::Cancelled, true));
    let (_, contents) = Package::open(&path, &[]).unwrap();
    // 이제는 기억해 둔 것이 있어 다시 풀어 보지 않는다.
    assert!(!is_unread(&path));
    let (mut package, again) = Package::open_until(&path, &[], &|| true).unwrap();
    assert_eq!(names(&again), names(&contents));
    assert!(read(&mut package, &again.entries[1], None).unwrap() == noise);
    lab.put("일.tar.gz", gz(&tar(&[("다른 것.txt", b"1")])));
    assert!(is_unread(&path));
    assert!(!is_unread(&lab.put("일.tar", tar(&[("a.txt", b"1")]))));
}

#[test]
fn nothing_escapes_from_any_format() {
    let lab = Lab::new();
    let items: [Item; 3] = [("../밖.txt", b"x"), ("안/../../밖.txt", b"x"), ("안/a.txt", b"x")];
    // rar를 만드는 라이브러리는 이런 이름을 받지 않는다.
    let samples = [
        ("밖.7z", seven_z(&items, How::default())),
        ("밖.alz", alz(&items)),
        ("밖.egg", egg(&items, false)),
        ("밖.tar", tar(&items)),
        ("밖.tgz", gz(&tar(&items))),
    ];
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
    let samples = [
        seven_z(&items, solid),
        rar(&items, solid),
        rar(&items, How::default()),
        alz(&items),
        egg(&items, true),
        gz(&tar(&items)),
        bz2(&tar(&items)),
        xz(&tar(&items)),
    ];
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

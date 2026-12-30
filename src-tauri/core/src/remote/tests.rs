use super::{samples::*, *};
use std::sync::atomic::Ordering;

fn enter(host: &Host) -> (Joined, Yes) {
    let talk = Yes::default();
    let spot = Spot::read(&host.address).unwrap();
    let joined = join(&spot, &login(), None, &talk).unwrap_or_else(|error| panic!("{}: {error:?}", host.address));
    (joined, talk)
}

fn names(items: &[Item]) -> Vec<String> {
    let mut names: Vec<_> =
        items.iter().map(|item| format!("{}{}", item.name, if item.is_dir { "/" } else { "" })).collect();
    names.sort();
    names
}

fn take(server: &dyn Server, path: &str, from: u64) -> Result<Vec<u8>> {
    let mut all = Vec::new();
    server.read(path, from, &mut |part| {
        all.extend_from_slice(part);
        Ok(())
    })?;
    Ok(all)
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
    result.unwrap_err().code
}

const NEVER: &dyn Fn() -> bool = &|| false;

/// 어떤 서버든 똑같이 되어야 하는 것
fn everything_works(kind: Kind) {
    let host = Host::new(kind);
    let photo = host.put("여행 사진/바다 #1%.txt", "0123456789");
    host.put("여행 사진/안쪽/깊이.txt", "깊은 곳");
    host.put("빈 파일.txt", "");
    std::fs::File::options()
        .write(true)
        .open(&photo)
        .and_then(|file| file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)))
        .unwrap();
    let (joined, _) = enter(&host);
    let server = joined.server.as_ref();
    assert_eq!(joined.home, "/", "{kind:?}");

    // 보기
    assert_eq!(names(&server.list("/", NEVER).unwrap()), ["빈 파일.txt", "여행 사진/"], "{kind:?}");
    let inside = server.list("/여행 사진", NEVER).unwrap();
    assert_eq!(names(&inside), ["바다 #1%.txt", "안쪽/"], "{kind:?}");
    let shown = server.stat("/여행 사진/바다 #1%.txt").unwrap();
    assert_eq!((shown.size, shown.is_dir, shown.name.as_str()), (10, false, "바다 #1%.txt"), "{kind:?}");
    if kind != Kind::OldFtp {
        assert_eq!(shown.modified, 1_700_000_000_000, "{kind:?}");
    }
    assert!(server.stat("/여행 사진").unwrap().is_dir, "{kind:?}");
    assert!(server.stat("/").unwrap().is_dir, "{kind:?}");
    assert_eq!(code(server.stat("/없는 것.txt")), ErrorCode::NotFound, "{kind:?}");
    assert_eq!(code(server.list("/없는 폴더", NEVER)), ErrorCode::NotFound, "{kind:?}");

    // 받기
    assert_eq!(take(server, "/여행 사진/바다 #1%.txt", 0).unwrap(), b"0123456789", "{kind:?}");
    assert_eq!(take(server, "/여행 사진/바다 #1%.txt", 7).unwrap(), b"789", "{kind:?}");
    assert_eq!(take(server, "/빈 파일.txt", 0).unwrap(), b"", "{kind:?}");
    assert_eq!(code(take(server, "/없는 것.txt", 0)), ErrorCode::NotFound, "{kind:?}");
    let stopped = server.read("/여행 사진/바다 #1%.txt", 0, &mut |_| Err(AppError::cancelled()));
    assert_eq!(code(stopped), ErrorCode::Cancelled, "{kind:?}");

    // 올리기. 블록보다 큰 것과 빈 것까지
    let big: Vec<u8> = (0..BLOCK * 3 + 17).map(|at| (at * 7 % 251) as u8).collect();
    server.write("/새 폴더에 올린 것.bin", 0, big.len() as u64, &mut big.as_slice()).unwrap();
    assert!(host.read("새 폴더에 올린 것.bin") == big, "{kind:?}");
    assert!(take(server, "/새 폴더에 올린 것.bin", 0).unwrap() == big, "{kind:?}");
    server.write("/빈 것.txt", 0, 0, &mut "".as_bytes()).unwrap();
    assert_eq!(host.read("빈 것.txt"), b"", "{kind:?}");
    server.write("/새 폴더에 올린 것.bin", 0, 3, &mut "짧".as_bytes()).unwrap();
    assert_eq!(host.read("새 폴더에 올린 것.bin"), "짧".as_bytes(), "{kind:?}");
    if server.resume_from(u64::MAX) > 0 {
        server.write("/새 폴더에 올린 것.bin", 3, 6, &mut "게".as_bytes()).unwrap();
        assert_eq!(host.read("새 폴더에 올린 것.bin"), "짧게".as_bytes(), "{kind:?}");
    }
    server.set_modified("/빈 것.txt", 1_600_000_000_000);

    // 바꾸기
    server.make_dir("/새 폴더").unwrap();
    assert_eq!(code(server.make_dir("/새 폴더")), ErrorCode::AlreadyExists, "{kind:?}");
    server.rename("/빈 것.txt", "/새 폴더/옮긴 것.txt").unwrap();
    assert!(host.has("새 폴더/옮긴 것.txt") && !host.has("빈 것.txt"), "{kind:?}");
    assert_eq!(code(server.rename("/빈 파일.txt", "/새 폴더/옮긴 것.txt")), ErrorCode::AlreadyExists, "{kind:?}");
    assert_eq!(code(server.rename("/없는 것.txt", "/있을 것.txt")), ErrorCode::NotFound, "{kind:?}");
    server.rename("/여행 사진", "/사진").unwrap();
    assert!(host.has("사진/안쪽/깊이.txt"), "{kind:?}");
    if let Some(done) = server.copy("/사진/안쪽/깊이.txt", "/새 폴더/깊이.txt", NEVER) {
        done.unwrap();
        assert_eq!(host.read("새 폴더/깊이.txt"), "깊은 곳".as_bytes(), "{kind:?}");
        let again = server.copy("/빈 파일.txt", "/새 폴더/깊이.txt", NEVER).unwrap();
        assert_eq!(code(again), ErrorCode::AlreadyExists);
        server.remove_file("/새 폴더/깊이.txt").unwrap();
    }

    // 지우기
    assert!(server.remove_dir("/새 폴더").is_err(), "{kind:?}: 비지 않은 폴더");
    assert!(host.has("새 폴더/옮긴 것.txt"), "{kind:?}");
    server.remove_file("/새 폴더/옮긴 것.txt").unwrap();
    server.remove_dir("/새 폴더").unwrap();
    assert!(!host.has("새 폴더"), "{kind:?}");
    assert_eq!(code(server.remove_file("/없는 것.txt")), ErrorCode::NotFound, "{kind:?}");

    // 모두 훑기
    let mut seen = Vec::new();
    walk(server, "/", NEVER, &mut |dir, items| {
        seen.extend(items.iter().map(|item| format!("{}/{}", dir.trim_end_matches('/'), item.name)));
        true
    })
    .unwrap();
    seen.sort();
    let all =
        ["/빈 파일.txt", "/사진", "/사진/바다 #1%.txt", "/사진/안쪽", "/사진/안쪽/깊이.txt", "/새 폴더에 올린 것.bin"];
    assert_eq!(seen, all, "{kind:?}");

    // 자리가 모자람
    host.ways.is_full.store(true, Ordering::Relaxed);
    let full = server.write("/많은 것.bin", 0, big.len() as u64, &mut big.as_slice());
    assert_eq!(code(full), ErrorCode::DiskFull, "{kind:?}");
    host.ways.is_full.store(false, Ordering::Relaxed);
    assert!(server.list("/", NEVER).is_ok(), "{kind:?}: 실패한 뒤에도 쓸 수 있다");
    server.close();
}

#[test]
fn sftp_works() {
    everything_works(Kind::Sftp);
}

#[test]
fn ftp_works() {
    everything_works(Kind::Ftp);
}

#[test]
fn safe_ftp_works() {
    everything_works(Kind::Ftps);
}

#[test]
fn old_ftp_works() {
    everything_works(Kind::OldFtp);
}

#[test]
fn webdav_works() {
    everything_works(Kind::Dav);
}

#[test]
fn webdav_with_digest_works() {
    everything_works(Kind::DavDigest);
}

#[test]
fn safe_webdav_works() {
    everything_works(Kind::Davs);
}

#[test]
fn a_wrong_password_is_told_apart() {
    for kind in KINDS {
        let host = Host::new(kind);
        let spot = Spot::read(&host.address).unwrap();
        let wrong = Login { password: Some(Secret::new("틀림")), ..login() };
        assert_eq!(
            join(&spot, &wrong, None, &Yes::default()).err().unwrap().code,
            ErrorCode::WrongPassword,
            "{kind:?}"
        );
        let nobody = Login::default();
        assert_eq!(join(&spot, &nobody, None, &Yes::default()).err().unwrap().code, ErrorCode::LoginNeeded, "{kind:?}");
    }
}

#[test]
fn guests_are_let_in_only_where_they_are_welcome() {
    for kind in [Kind::Ftp, Kind::OldFtp, Kind::Dav, Kind::Davs] {
        let host = Host::new(kind);
        let spot = Spot::read(&host.address).unwrap();
        let guest = Login { guest: true, ..Login::default() };
        assert_eq!(join(&spot, &guest, None, &Yes::default()).err().unwrap().code, ErrorCode::LoginNeeded, "{kind:?}");
        host.ways.takes_guests.store(true, Ordering::Relaxed);
        let talk = Yes::default();
        assert!(join(&spot, &guest, None, &talk).is_ok(), "{kind:?}");
        // 보낼 비밀번호가 없으면 암호화하지 않는다고 묻지 않는다.
        assert!(!talk.asked.lock().iter().any(|asked| matches!(asked, Question::Plain { .. })), "{kind:?}");
    }
}

/// 처음에는 묻고, 믿기로 한 뒤에는 묻지 않고, 서버가 달라지면 다시 묻는다.
#[test]
fn servers_are_trusted_once() {
    for kind in [Kind::Sftp, Kind::Ftps, Kind::Davs] {
        let host = Host::new(kind);
        let spot = Spot::read(&host.address).unwrap();
        let (joined, talk) = enter(&host);
        let is_first = match talk.asked.lock().as_slice() {
            [Question::NewServer { fingerprint }] => kind == Kind::Sftp && fingerprint.starts_with("SHA256:"),
            [Question::UnknownCertificate { fingerprint }] => kind != Kind::Sftp && fingerprint.len() == 95,
            _ => false,
        };
        assert!(is_first, "{kind:?}: {:?}", talk.asked.lock());

        let again = Yes::default();
        assert!(join(&spot, &login(), joined.trust.as_deref(), &again).is_ok(), "{kind:?}");
        assert!(again.asked.lock().is_empty(), "{kind:?}");

        let other = Host::new(kind);
        let talk = Yes::default();
        talk.refuses.store(true, Ordering::Relaxed);
        let spot = Spot::read(&other.address).unwrap();
        let refused = join(&spot, &login(), joined.trust.as_deref(), &talk).err().unwrap();
        assert_eq!(refused.code, ErrorCode::Cancelled, "{kind:?}");
        assert!(matches!(talk.asked.lock().as_slice(), [Question::ChangedServer { .. }]), "{kind:?}");
        // 묻지 않고 접속할 때는 들어가지 않는다.
        assert_eq!(join(&spot, &login(), None, &Silent).err().unwrap().code, ErrorCode::LoginNeeded, "{kind:?}");
        assert_eq!(other.ways.joined.load(Ordering::Relaxed), 0, "{kind:?}");
    }
}

#[test]
fn passwords_are_not_sent_in_the_open_without_asking() {
    for (kind, can_encrypt) in [(Kind::Ftp, false), (Kind::Dav, false)] {
        let host = Host::new(kind);
        let spot = Spot::read(&host.address).unwrap();
        let (joined, talk) = enter(&host);
        assert_eq!(*talk.asked.lock(), [Question::Plain { can_encrypt }], "{kind:?}");
        assert_eq!(joined.trust.as_deref(), Some(PLAIN), "{kind:?}");
        assert!(join(&spot, &login(), Some(PLAIN), &Silent).is_ok(), "{kind:?}");
        assert_eq!(join(&spot, &login(), None, &Silent).err().unwrap().code, ErrorCode::LoginNeeded, "{kind:?}");
    }
}

/// 보는 데에는 비밀번호를 묻지 않는 서버도 있다. 바꿀 때 묻는데 알려 주지 않으면 올릴 길이 없다.
#[test]
fn a_password_is_given_when_only_changing_things_needs_one() {
    for kind in [Kind::Dav, Kind::DavDigest, Kind::Davs] {
        let host = Host::new(kind);
        host.ways.shows_all.store(true, Ordering::Relaxed);
        let (joined, talk) = enter(&host);
        let server = joined.server.as_ref();
        let is_plain = matches!(talk.asked.lock().as_slice(), [Question::Plain { can_encrypt: false }]);
        assert_eq!(is_plain, kind != Kind::Davs, "{kind:?}: {:?}", talk.asked.lock());
        server.write("/올린 것.txt", 0, 6, &mut "가나".as_bytes()).unwrap();
        assert_eq!(host.read("올린 것.txt"), "가나".as_bytes(), "{kind:?}");
        server.make_dir("/새 폴더").unwrap();
        server.rename("/올린 것.txt", "/새 폴더/옮긴 것.txt").unwrap();

        // 바꾸는 것이 먼저여도 된다.
        let (joined, _) = enter(&host);
        joined.server.remove_file("/새 폴더/옮긴 것.txt").unwrap();
        // 적은 로그인이 없으면 필요하다고 한다.
        let guest = Login { guest: true, ..Login::default() };
        let spot = Spot::read(&host.address).unwrap();
        let guest = join(&spot, &guest, None, &Yes::default()).unwrap();
        assert_eq!(code(guest.server.write("/a.txt", 0, 1, &mut "a".as_bytes())), ErrorCode::LoginNeeded, "{kind:?}");
    }
}

#[test]
fn an_ftp_address_can_turn_into_a_safe_one() {
    let host = Host::new(Kind::Ftps);
    let spot = Spot::read(&host.address.replace("ftps:", "ftp:")).unwrap();
    let talk = Yes::default();
    talk.encrypts.store(true, Ordering::Relaxed);
    let joined = join(&spot, &login(), None, &talk).unwrap();
    assert_eq!(joined.scheme, Scheme::Ftps);
    assert!(joined.server.list("/", NEVER).is_ok());
    let asked = talk.asked.lock();
    assert!(
        matches!(asked.as_slice(), [Question::Plain { can_encrypt: true }, Question::UnknownCertificate { .. }]),
        "{asked:?}"
    );
}

#[test]
fn a_second_code_is_asked_for() {
    let host = Host::new(Kind::Sftp);
    host.ways.asks_code.store(true, Ordering::Relaxed);
    let (_, talk) = enter(&host);
    let code = Question::Code { prompt: "Verification code:".into(), echo: false };
    assert_eq!(talk.asked.lock().last(), Some(&code));
}

/// 비밀번호가 틀렸다고 적어 두면 사용자가 다시 로그인할 때까지 접속하지 않는다. 끊긴 것과 헷갈리면 안 된다.
#[test]
fn a_line_that_drops_while_logging_in_is_not_a_wrong_password() {
    let host = Host::new(Kind::Sftp);
    host.ways.cuts_login.store(true, Ordering::Relaxed);
    let spot = Spot::read(&host.address).unwrap();
    let failed = join(&spot, &login(), None, &Yes::default()).err().unwrap();
    assert_eq!(failed.code, ErrorCode::Disconnected, "{failed:?}");
}

#[test]
fn a_server_that_says_nothing_while_logging_in_can_be_given_up() {
    let host = Host::new(Kind::Sftp);
    let trust = enter(&host).0.trust;
    host.ways.stalls_login.store(true, Ordering::Relaxed);
    let spot = Spot::read(&host.address).unwrap();
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let since = std::time::Instant::now();
        let talk = Until(&|| since.elapsed() > Duration::from_millis(300));
        let _ = tell.send(join(&spot, &login(), trust.as_deref(), &talk).err().map(|error| error.code));
    });
    assert_eq!(told.recv_timeout(Duration::from_secs(8)), Ok(Some(ErrorCode::Cancelled)));
}

#[test]
fn keys_open_the_door() {
    use russh::keys::{ssh_key::LineEnding, Algorithm, HashAlg, PrivateKey};
    let host = Host::new(Kind::Sftp);
    let spot = Spot::read(&host.address).unwrap();
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let file = host.root().join("id");
    let locked = host.root().join("id-locked");
    key.write_openssh_file(&file, LineEnding::LF).unwrap();
    key.encrypt(&mut rand::rng(), "열쇠 암호").unwrap().write_openssh_file(&locked, LineEnding::LF).unwrap();
    let with = |file: &PathBuf, password: Option<&str>| Login {
        user: USER.into(),
        password: password.map(Secret::new),
        key: Some(file.clone()),
        guest: false,
    };
    let fails = |login: Login| join(&spot, &login, None, &Yes::default()).err().unwrap().code;
    assert_eq!(fails(with(&file, None)), ErrorCode::WrongPassword, "서버가 모르는 키");
    *host.ways.key.lock() = Some(key.public_key().fingerprint(HashAlg::Sha256).to_string());
    assert!(join(&spot, &with(&file, None), None, &Yes::default()).is_ok());
    assert!(join(&spot, &with(&locked, Some("열쇠 암호")), None, &Yes::default()).is_ok());
    assert_eq!(fails(with(&locked, None)), ErrorCode::LoginNeeded);
    assert_eq!(fails(with(&locked, Some("틀림"))), ErrorCode::WrongPassword);
    assert_eq!(fails(with(&host.root().join("없음"), None)), ErrorCode::NotFound);
    // 키 다음에 번호를 하나 더 묻는 서버
    host.ways.asks_code.store(true, Ordering::Relaxed);
    let talk = Yes::default();
    assert!(join(&spot, &with(&file, None), None, &talk).is_ok());
    assert!(matches!(talk.asked.lock().last(), Some(Question::Code { .. })));
}

#[test]
fn a_cut_line_is_noticed() {
    for kind in KINDS {
        let host = Host::new(kind);
        let big = vec![7u8; 4 << 20];
        host.put("큰 것.bin", &big);
        let (joined, talk) = enter(&host);
        host.ways.cut_after(1 << 20);
        let mut got = 0;
        let cut = joined.server.read("/큰 것.bin", 0, &mut |part| {
            got += part.len();
            Ok(())
        });
        // 말없이 끊긴 것을 다 받은 줄로 알 수도 있어서, 크기는 받는 쪽에서 한 번 더 본다.
        assert!(cut.is_err_and(|error| error.code == ErrorCode::Disconnected) || got < big.len(), "{kind:?}");
        assert!(got < big.len(), "{kind:?}");
        drop(talk);
        // 다시 접속하면 이어서 받을 수 있다.
        let (joined, _) = enter(&host);
        assert_eq!(take(joined.server.as_ref(), "/큰 것.bin", got as u64).unwrap().len(), big.len() - got, "{kind:?}");
    }
}

#[test]
fn many_can_work_at_once() {
    for kind in [Kind::Sftp, Kind::Ftp, Kind::Dav] {
        let host = Host::new(kind);
        (0..12).for_each(|at| drop(host.put(&format!("{at}.txt"), format!("{at}").repeat(50_000))));
        let (joined, _) = enter(&host);
        std::thread::scope(|scope| {
            for at in 0..12 {
                let server = joined.server.clone();
                scope.spawn(move || {
                    let text = take(server.as_ref(), &format!("/{at}.txt"), 0).unwrap();
                    assert_eq!(text, format!("{at}").repeat(50_000).as_bytes(), "{kind:?}");
                    assert_eq!(server.list("/", NEVER).unwrap().len(), 12, "{kind:?}");
                });
            }
        });
    }
}

/// 점으로 시작하는 이름은 목록에 적어 주지 않는 서버가 많다. 거기 있는데 없는 줄 알고 덮어쓰면 잃는다.
#[test]
fn what_an_old_server_leaves_out_of_its_list_is_still_there() {
    for knows_little in [false, true] {
        let host = Host::new(Kind::OldFtp);
        host.ways.knows_little.store(knows_little, Ordering::Relaxed);
        host.put("집/.htaccess", "서버 것");
        host.put("집/.설정/a", "");
        host.put("집/a.txt", "새 것");
        let (joined, _) = enter(&host);
        let server = joined.server.as_ref();
        assert_eq!(names(&server.list("/집", NEVER).unwrap()), ["a.txt"]);
        assert_eq!(code(server.rename("/집/a.txt", "/집/.htaccess")), ErrorCode::AlreadyExists, "{knows_little}");
        assert_eq!((host.read("집/.htaccess"), host.has("집/a.txt")), ("서버 것".into(), true));
        assert!(!server.stat("/집/.htaccess").unwrap().is_dir, "{knows_little}");
        assert!(server.stat("/집/.설정").unwrap().is_dir, "{knows_little}");
        assert_eq!(code(server.make_dir("/집/.설정")), ErrorCode::AlreadyExists, "{knows_little}");
        assert_eq!(code(server.stat("/집/.없는 것")), ErrorCode::NotFound, "{knows_little}");
        server.rename("/집/a.txt", "/집/.새 이름").unwrap();
        assert_eq!(host.read("집/.새 이름"), "새 것".as_bytes());
    }
}

#[test]
fn addresses_are_read_in_every_form() {
    let text = |text: &str| Spot::read(text).map(|spot| spot.text());
    for (from, to) in [
        ("sftp://Nas.Example:22/home/사진/", "sftp://nas.example/home/사진"),
        (r"sftp:\nas.example\home\사진", "sftp://nas.example/home/사진"),
        (r"sftp://nas.example/home\사진", "sftp://nas.example/home/사진"),
        ("ftp://[::1]:2121", "ftp://[::1]:2121"),
        ("https://a.example/dav/../x/./y", "https://a.example/x/y"),
        ("https://a.example/../..", "https://a.example"),
    ] {
        assert_eq!(text(from).as_deref(), Some(to));
    }
    for other in
        [r"C:\사진", r"\\nas\사진", "sftp", "sftp:", "sftp://", "sftp:사진", "smb://a/b", "ftp://a:0/", "/home"]
    {
        assert_eq!(text(other), None, "{other}");
    }
}

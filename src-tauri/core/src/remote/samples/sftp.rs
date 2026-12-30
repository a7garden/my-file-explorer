use super::{seconds, set_time, Ways, CODE, PASSWORD, USER};
use crate::remote::RUNTIME;
use russh::{
    keys::{Algorithm, HashAlg, PrivateKey},
    server::{Auth, ChannelOpenHandle, Config, Msg, Response, Session, VerifiedPublicKey},
    Channel, ChannelId, MethodKind, MethodSet,
};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, SftpString, Status, StatusCode,
};
use std::{
    collections::HashMap,
    fs,
    io::{ErrorKind, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{atomic::Ordering, Arc},
    time::Duration,
};

struct Guest {
    ways: Arc<Ways>,
    channels: HashMap<ChannelId, Channel<Msg>>,
    knows_password: bool,
}

/// 켤 때마다 키를 새로 만들어서, 다른 서버로 보인다.
pub fn start(ways: Arc<Ways>) -> u16 {
    let mut config = Config::default();
    config.auth_rejection_time = Duration::from_millis(1);
    config.auth_rejection_time_initial = Some(Duration::ZERO);
    config.keys = vec![PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()];
    config.nodelay = true;
    let config = Arc::new(config);
    let door = RUNTIME.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
    let port = door.local_addr().unwrap().port();
    RUNTIME.spawn(async move {
        while let Ok((stream, _)) = door.accept().await {
            if ways.is_down.load(Ordering::Relaxed) {
                ways.knocked.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            let guest = Guest { ways: ways.clone(), channels: HashMap::new(), knows_password: false };
            let config = config.clone();
            tokio::spawn(async move {
                if let Ok(running) = russh::server::run_stream(config, stream, guest).await {
                    let _ = running.await;
                }
            });
        }
    });
    port
}

fn refuse(methods: &[MethodKind], is_part: bool) -> Auth {
    Auth::Reject { proceed_with_methods: Some(MethodSet::from(methods)), partial_success: is_part }
}

impl russh::server::Handler for Guest {
    type Error = russh::Error;

    async fn auth_none(&mut self, _user: &str) -> Result<Auth, russh::Error> {
        let methods: &[MethodKind] = if self.ways.asks_code.load(Ordering::Relaxed) {
            &[MethodKind::KeyboardInteractive, MethodKind::PublicKey]
        } else {
            &[MethodKind::Password, MethodKind::PublicKey]
        };
        Ok(refuse(methods, false))
    }

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, russh::Error> {
        if self.ways.cuts_login.load(Ordering::Relaxed) {
            return Err(russh::Error::Disconnect);
        }
        if self.ways.stalls_login.load(Ordering::Relaxed) {
            std::future::pending::<()>().await;
        }
        let is_right = self.ways.is_welcome(user, password);
        Ok(if is_right { Auth::Accept } else { refuse(&[MethodKind::Password], false) })
    }

    async fn auth_publickey(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Result<Auth, russh::Error> {
        let fingerprint = key.public_key.fingerprint(HashAlg::Sha256).to_string();
        if user != USER || self.ways.key.lock().as_ref() != Some(&fingerprint) {
            return Ok(refuse(&[MethodKind::Password], false));
        }
        self.knows_password = true;
        Ok(match self.ways.asks_code.load(Ordering::Relaxed) {
            true => refuse(&[MethodKind::KeyboardInteractive], true),
            false => Auth::Accept,
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _submethods: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, russh::Error> {
        let ask = |prompt: &'static str| Auth::Partial {
            name: "".into(),
            instructions: "".into(),
            prompts: vec![(prompt.into(), false)].into(),
        };
        let answer = response.and_then(|mut response| response.next().map(|one| one.to_vec()));
        Ok(match (answer, self.knows_password) {
            (None, false) => ask("Password: "),
            (None, true) => ask("Verification code: "),
            (Some(answer), false) if user == USER && answer == PASSWORD.as_bytes() => {
                self.knows_password = true;
                ask("Verification code: ")
            }
            (Some(answer), true) if answer == CODE.as_bytes() => Auth::Accept,
            _ => refuse(&[MethodKind::KeyboardInteractive], false),
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), russh::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        _name: &str,
        session: &mut Session,
    ) -> Result<(), russh::Error> {
        let channel = self.channels.remove(&id).unwrap();
        session.channel_success(id)?;
        self.ways.joined.fetch_add(1, Ordering::Relaxed);
        let desk = Desk {
            ways: self.ways.clone(),
            files: HashMap::new(),
            dirs: HashMap::new(),
            next: 0,
            session: session.handle(),
        };
        russh_sftp::server::run(channel.into_stream(), desk).await;
        Ok(())
    }
}

/// 파일을 다루는 쪽
struct Desk {
    ways: Arc<Ways>,
    files: HashMap<String, fs::File>,
    dirs: HashMap<String, Vec<File>>,
    next: u32,
    session: russh::server::Handle,
}

type Done<T> = Result<T, StatusCode>;

fn odd(error: std::io::Error) -> StatusCode {
    match error.kind() {
        ErrorKind::NotFound => StatusCode::NoSuchFile,
        ErrorKind::PermissionDenied => StatusCode::PermissionDenied,
        _ => StatusCode::Failure,
    }
}

fn fine(id: u32) -> Status {
    Status { id, status_code: StatusCode::Ok, error_message: "Ok".into(), language_tag: "en".into() }
}

impl Desk {
    fn real(&self, path: &SftpString) -> PathBuf {
        self.ways.real(path.to_str().unwrap())
    }

    fn about(path: &PathBuf) -> Done<FileAttributes> {
        let about = fs::metadata(path).map_err(odd)?;
        let at = Some(seconds(path) as u32);
        let mode = if about.is_dir() { 0o040_755 } else { 0o100_644 };
        Ok(FileAttributes {
            size: Some(about.len()),
            atime: at,
            mtime: at,
            permissions: Some(mode),
            ..FileAttributes::empty()
        })
    }

    async fn spend(&self, size: usize) -> Done<()> {
        if self.ways.spend(size) {
            return Ok(());
        }
        let _ = self.session.disconnect(russh::Disconnect::ByApplication, String::new(), String::new()).await;
        Err(StatusCode::ConnectionLost)
    }

    fn name(&mut self) -> String {
        self.next += 1;
        self.next.to_string()
    }
}

fn key(handle: &SftpHandle) -> String {
    String::from_utf8_lossy(handle.as_bytes()).into_owned()
}

impl russh_sftp::server::Handler for Desk {
    type Error = StatusCode;

    fn unimplemented(&self) -> StatusCode {
        StatusCode::OpUnsupported
    }

    async fn open(&mut self, id: u32, path: SftpString, flags: OpenFlags, _: FileAttributes) -> Done<Handle> {
        self.spend(0).await?;
        let is_write = flags.contains(OpenFlags::WRITE);
        let file = fs::File::options()
            .read(true)
            .write(is_write)
            .create(flags.contains(OpenFlags::CREATE))
            .truncate(flags.contains(OpenFlags::TRUNCATE))
            .open(self.real(&path))
            .map_err(odd)?;
        let name = self.name();
        self.files.insert(name.clone(), file);
        Ok(Handle { id, handle: name.into() })
    }

    async fn close(&mut self, id: u32, handle: SftpHandle) -> Done<Status> {
        self.files.remove(&key(&handle));
        self.dirs.remove(&key(&handle));
        Ok(fine(id))
    }

    async fn read(&mut self, id: u32, handle: SftpHandle, offset: u64, len: u32) -> Done<Data> {
        self.spend(len as usize).await?;
        let file = self.files.get_mut(&key(&handle)).ok_or(StatusCode::Failure)?;
        file.seek(SeekFrom::Start(offset)).map_err(odd)?;
        let mut data = Vec::new();
        file.take(u64::from(len)).read_to_end(&mut data).map_err(odd)?;
        if data.is_empty() {
            return Err(StatusCode::Eof);
        }
        Ok(Data { id, data })
    }

    async fn write(&mut self, id: u32, handle: SftpHandle, offset: u64, data: Vec<u8>) -> Done<Status> {
        self.spend(data.len()).await?;
        if self.ways.is_full.load(Ordering::Relaxed) {
            return Ok(Status {
                status_code: StatusCode::Failure,
                error_message: "No space left on device".into(),
                ..fine(id)
            });
        }
        let file = self.files.get_mut(&key(&handle)).ok_or(StatusCode::Failure)?;
        file.seek(SeekFrom::Start(offset)).map_err(odd)?;
        file.write_all(&data).map_err(odd)?;
        Ok(fine(id))
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Done<Attrs> {
        self.stat(id, path).await
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Done<Attrs> {
        self.spend(0).await?;
        Ok(Attrs { id, attrs: Self::about(&self.real(&path))? })
    }

    async fn fstat(&mut self, id: u32, handle: SftpHandle) -> Done<Attrs> {
        let file = self.files.get(&key(&handle)).ok_or(StatusCode::Failure)?;
        let size = Some(file.metadata().map_err(odd)?.len());
        Ok(Attrs { id, attrs: FileAttributes { size, ..FileAttributes::empty() } })
    }

    async fn setstat(&mut self, id: u32, path: SftpString, attrs: FileAttributes) -> Done<Status> {
        if let Some(at) = attrs.mtime {
            set_time(&self.real(&path), u64::from(at));
        }
        Ok(fine(id))
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Done<Handle> {
        self.spend(0).await?;
        let mut files = Vec::new();
        for entry in fs::read_dir(self.real(&path)).map_err(odd)?.flatten() {
            files.push(File::new(entry.file_name().to_string_lossy().into_owned(), Self::about(&entry.path())?));
        }
        let odd = self.ways.odd_names(path.to_str().unwrap()).into_iter();
        let about = FileAttributes { size: Some(1), permissions: Some(0o100_644), ..FileAttributes::empty() };
        files.extend(odd.map(|name| File::new(name.to_string(), about.clone())));
        let name = self.name();
        self.dirs.insert(name.clone(), files);
        Ok(Handle { id, handle: name.into() })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Done<Name> {
        let files = self.dirs.get_mut(&key(&handle)).map(std::mem::take).unwrap_or_default();
        if files.is_empty() {
            return Err(StatusCode::Eof);
        }
        Ok(Name { id, files })
    }

    async fn remove(&mut self, id: u32, path: SftpString) -> Done<Status> {
        self.spend(0).await?;
        fs::remove_file(self.real(&path)).map_err(odd).map(|()| fine(id))
    }

    async fn mkdir(&mut self, id: u32, path: SftpString, _: FileAttributes) -> Done<Status> {
        self.spend(0).await?;
        fs::create_dir(self.real(&path)).map_err(odd).map(|()| fine(id))
    }

    async fn rmdir(&mut self, id: u32, path: SftpString) -> Done<Status> {
        self.spend(0).await?;
        fs::remove_dir(self.real(&path)).map_err(odd).map(|()| fine(id))
    }

    async fn rename(&mut self, id: u32, from: SftpString, to: SftpString) -> Done<Status> {
        self.spend(0).await?;
        fs::rename(self.real(&from), self.real(&to)).map_err(odd).map(|()| fine(id))
    }

    async fn realpath(&mut self, id: u32, _path: SftpString) -> Done<Name> {
        Ok(Name { id, files: vec![File::dummy("/")] })
    }
}

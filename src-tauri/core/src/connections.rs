//! 사용자가 등록한 주소. 언제 접속하고 언제 끊는지를 여기에서만 정한다.
//!
//! - 공유 폴더(SMB)는 Windows가 접속하고, SFTP, FTP, WebDAV 서버에는 `remote`가 접속한다.
//! - 등록한 주소에만 접속한다. 앱을 켤 때는 접속하지 않고, 처음 쓸 때 접속한다. 30분 동안 쓰지 않으면 끊는다.
//! - 비밀번호는 Windows 자격 증명 관리자에만 맡긴다. 기록, 알림, 오류 문구에는 적지 않는다.

use crate::{
    error::{AppError, ErrorCode, Result},
    model::{Address, AddressKind, Connection, ConnectionDraft, LoginDraft, Space},
    ops::{Volume, Volumes},
    paths,
    platform::{self, Login},
    remote::{self, Joined, Scheme, Server, Silent, Spot, Talk, Until},
    store::{Registered, Store},
    watch::DirWatcher,
};
use parking_lot::{Mutex, RwLock};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};

mod far;

const IDLE: Duration = Duration::from_secs(30 * 60);
/// 앱을 닫을 때 답하지 않는 서버를 기다리는 시간
const FAREWELL: Duration = Duration::from_millis(1500);
/// 목록을 읽을 때마다 남은 용량까지 묻지 않게 한다.
const MEASURE: Duration = Duration::from_secs(5);
/// 옮기다가 끊긴 서버가 돌아왔는지 볼 때 기다리는 시간. 그동안은 그만두기를 눌러도 듣지 못한다
const KNOCK: Duration = Duration::from_secs(4);

/// 사용자가 시키지 않았을 때 그 자리를 들여다봐도 되는지
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Peek {
    Now,
    /// 등록했지만 접속하지 않은 곳. 누르면 접속해서 열린다
    Asleep,
    /// 등록하지 않은 다른 컴퓨터
    Stranger,
}

#[derive(Clone, Default)]
struct State {
    live: bool,
    broken: bool,
    /// 적어 둔 아이디로는 들어갈 수 없었음. 거듭 틀리면 계정이 잠길 수 있어, 다시 로그인할 때까지 쓰지 않는다
    rejected: bool,
    used: Option<Instant>,
    space: Option<Space>,
    measured: Option<Instant>,
    /// 접속해 있는 SFTP, FTP, WebDAV 서버
    server: Option<Arc<dyn Server>>,
    /// 서버에 들어간 로그인. 잠깐 끊겼을 때 다시 묻지 않으려고, 사용자가 끊을 때까지 기억만 한다
    login: Option<remote::Login>,
}

/// 접속하는 데 쓰는 것
enum Way {
    /// 공유 폴더(SMB)
    Share(Login),
    Server(remote::Login),
}

/// 접속한 서버와 거기에 들어간 로그인. 공유 폴더는 Windows가 들고 있어서 없다
type Live = Option<(Joined, remote::Login)>;

pub struct Connections {
    store: Arc<Store>,
    watcher: Arc<DirWatcher>,
    announce: Box<dyn Fn(Vec<Connection>) + Send + Sync>,
    rows: RwLock<Vec<Registered>>,
    states: Mutex<HashMap<i64, State>>,
    /// 여러 곳에서 함께 열어도 한 번만 접속하게 줄을 세운다
    turns: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    idle: Duration,
}

fn needs_login() -> AppError {
    AppError::new(ErrorCode::LoginNeeded, "로그인이 필요합니다")
}

fn unknown() -> AppError {
    AppError::new(ErrorCode::NotFound, "등록한 주소가 아닙니다")
}

impl Connections {
    /// `announce`는 연결 목록이 바뀔 때마다 불린다.
    pub fn new(
        store: Arc<Store>,
        watcher: Arc<DirWatcher>,
        announce: impl Fn(Vec<Connection>) + Send + Sync + 'static,
    ) -> Result<Self> {
        Self::with(store, watcher, announce, IDLE)
    }

    fn with(
        store: Arc<Store>,
        watcher: Arc<DirWatcher>,
        announce: impl Fn(Vec<Connection>) + Send + Sync + 'static,
        idle: Duration,
    ) -> Result<Self> {
        let rows = store.connections()?;
        // 지켜보기만 해도 Windows가 접속하므로, 접속할 때까지는 지켜보지 않는다.
        rows.iter().filter(|row| !paths::is_remote(&row.path)).for_each(|row| watcher.pause(&row.path));
        Ok(Self {
            store,
            watcher,
            announce: Box::new(announce),
            rows: RwLock::new(rows),
            states: Mutex::default(),
            turns: Mutex::default(),
            idle,
        })
    }

    pub fn list(&self) -> Vec<Connection> {
        let states = self.states.lock();
        let view = |row: &Registered| {
            let state = states.get(&row.id).cloned().unwrap_or_default();
            Connection {
                id: row.id,
                path: paths::display(&row.path),
                name: row.label.clone().unwrap_or_else(|| paths::address_name(&row.path)),
                renamed: row.label.is_some(),
                user: row.user.clone(),
                guest: row.guest,
                key: row.key_file.as_deref().map(paths::display),
                saved: row.saved,
                read_only: row.read_only,
                live: state.live,
                broken: state.broken,
                space: state.space,
            }
        };
        self.rows.read().iter().map(view).collect()
    }

    // ── 쓰기 전에 ─────────────────────────────────────────────

    /// 이 경로를 쓰기 전에 부른다. 연결한 곳이면 접속해 두고, 아니면 아무 일도 하지 않는다.
    pub fn reach(&self, path: &Path) -> Result<()> {
        self.find(path).map_or(Ok(()), |row| self.open(&row))
    }

    /// 연결한 곳을 읽는 일. 그사이 로그인이 풀렸으면 다시 접속해서 한 번 더 한다.
    pub fn with_login<T>(&self, path: &Path, mut work: impl FnMut() -> Result<T>) -> Result<T> {
        self.reach(path)?;
        match work().map_err(|e| self.noticed(path, e)) {
            Err(e) if e.code == ErrorCode::LoginNeeded && self.knows(path) => {
                self.reach(path)?;
                work().map_err(|e| self.noticed(path, e))
            }
            done => done,
        }
    }

    /// 바꾸거나 지울 수 있는 곳인지. 보기 전용으로 연결한 곳이면 오류다.
    pub fn check_writable(&self, path: &Path) -> Result<()> {
        match self.find(path) {
            Some(row) if row.read_only => {
                Err(AppError::new(ErrorCode::ReadOnly, "보기 전용으로 연결되어 있습니다").at(&row.path))
            }
            _ => Ok(()),
        }
    }

    pub fn knows(&self, path: &Path) -> bool {
        self.find(path).is_some()
    }

    pub fn peek(&self, path: &Path) -> Peek {
        match self.find(path) {
            Some(row) if self.is_live(row.id) => Peek::Now,
            Some(_) => Peek::Asleep,
            None if platform::share_of(path).is_some() || paths::is_remote(path) => Peek::Stranger,
            None => Peek::Now,
        }
    }

    /// 디스크처럼 들여다봐도 되는지. 서버는 접속해 있어도 물어보는 데 오래 걸려서 지나가다 들여다보지 않는다.
    pub fn glance(&self, path: &Path) -> Peek {
        if paths::is_remote(path) {
            Peek::Asleep
        } else {
            self.peek(path)
        }
    }

    // ── 서버 ──────────────────────────────────────────────────

    /// SFTP, FTP, WebDAV 서버와 그 안의 자리. 접속해 있지 않으면 접속한다.
    pub fn server(&self, path: &Path) -> Result<(Arc<dyn Server>, String)> {
        let spot = Spot::of(path).ok_or_else(unknown)?;
        let row = self.find(path).ok_or_else(|| unknown().at(path))?;
        self.open(&row)?;
        let server = self.states.lock().get(&row.id).and_then(|state| state.server.clone());
        let server = server.ok_or_else(|| AppError::new(ErrorCode::Disconnected, "서버와 연결이 끊겼습니다"));
        Ok((server.map_err(|error| error.at(&row.path))?, spot.path))
    }

    /// 서버에 묻는 일. 쉬는 동안 끊겼으면 다시 접속해서 한 번 더 묻는다.
    pub fn on_server<T>(&self, path: &Path, mut work: impl FnMut(&dyn Server, &str) -> Result<T>) -> Result<T> {
        let mut ask = || {
            let (server, place) = self.server(path)?;
            work(&*server, &place)
        };
        let told = match ask() {
            Err(error) if error.code == ErrorCode::Disconnected && self.drop_server(path) => ask(),
            told => told,
        };
        told.map_err(|error| if error.path.is_some() { error } else { self.noticed(path, error.at(path)) })
    }

    /// 끊긴 접속을 버린다. 접속해 있던 것이 아니면 `false`다.
    fn drop_server(&self, path: &Path) -> bool {
        let Some(row) = self.find(path) else { return false };
        let mut states = self.states.lock();
        let Some(state) = states.get_mut(&row.id).filter(|state| state.live) else { return false };
        state.live = false;
        state.server.take().is_some()
    }

    /// 연결한 곳에서 난 오류를 보고 끊겼는지, 다시 로그인해야 하는지를 적어 둔다.
    pub fn noticed(&self, path: &Path, mut error: AppError) -> AppError {
        use ErrorCode::{Disconnected, LoginNeeded, LoginRefused, WrongPassword};
        let Some(row) = self.find(path) else { return error };
        match error.code {
            LoginNeeded | WrongPassword | LoginRefused => {
                self.change(row.id, |state| state.live = false);
                error.code = LoginNeeded;
                error.at(&row.path)
            }
            Disconnected => {
                self.change(row.id, |state| (state.live, state.broken) = (false, true));
                error.at(&row.path)
            }
            _ => error,
        }
    }

    /// 목록을 읽은 뒤에 남은 용량을 새로 읽는다.
    pub fn measure(&self, path: &Path) {
        let Some(row) = self.find(path).filter(|row| self.is_live(row.id)) else { return };
        let server = self.states.lock().get(&row.id).and_then(|state| state.server.clone());
        let fresh = |state: &State| state.measured.is_some_and(|at| at.elapsed() < MEASURE);
        if !self.states.lock().get(&row.id).is_some_and(fresh) {
            let space = match server.zip(Spot::of(&row.path)) {
                Some((server, spot)) => server.space(&spot.path),
                None => platform::space(&row.path),
            };
            self.change(row.id, |state| (state.space, state.measured) = (space, Some(Instant::now())));
        }
    }

    // ── 등록과 로그인 ─────────────────────────────────────────

    /// 정말 열리는지 본 뒤에만 등록한다. 기다리는 동안 사용자가 그만두면 등록하지 않는다.
    pub fn add(&self, draft: ConnectionDraft, talk: &dyn Talk) -> Result<Connection> {
        let path = address_path(&draft.address)?;
        self.check_new(&path, None)?;
        let way = way_from(&path, &draft.login, None)?;
        let live = self.try_out(&path, &way, None, talk)?;
        let mut row = Registered { path, label: Some(draft.name), read_only: draft.read_only, ..Default::default() };
        self.take_in(&mut row, &live)?;
        remember(&mut row, &way, draft.login.save, None)?;
        row.id = self.store.add_connection(&row)?;
        self.reload()?;
        self.settle(&row, Ok(live))?;
        self.view(row.id)
    }

    /// 접속하면서 알게 된 것을 적는다. 폴더를 적지 않은 서버면 처음에 여는 폴더를 등록한다.
    fn take_in(&self, row: &mut Registered, live: &Live) -> Result<()> {
        let Some(((joined, _), spot)) = live.as_ref().zip(Spot::of(&row.path)) else { return Ok(()) };
        let path = if spot.path == "/" { joined.home.clone() } else { spot.path.clone() };
        let port = joined.port.filter(|port| *port != joined.scheme.port());
        let path = PathBuf::from(Spot { scheme: joined.scheme, port, path, ..spot }.text());
        if !paths::same(&path, &row.path) {
            self.check_new(&path, Some(row.id))?;
        }
        (row.path, row.trust) = (path, joined.trust.clone());
        Ok(())
    }

    /// 주소나 아이디를 바꾸면 새 주소가 열리는지 먼저 본다.
    pub fn edit(&self, id: i64, draft: ConnectionDraft, talk: &dyn Talk) -> Result<Connection> {
        let before = self.row(id)?;
        let path = address_path(&draft.address)?;
        self.check_new(&path, Some(id))?;
        let user = Some(draft.login.user.trim().to_string()).filter(|user| !user.is_empty() && !draft.login.guest);
        let same_login = paths::same(&path, &before.path)
            && draft.login.password.is_none()
            && (&user, draft.login.guest, &key_from(&draft.login)) == (&before.user, before.guest, &before.key_file);
        let mut live = None;
        let mut row = Registered { path, label: Some(draft.name), read_only: draft.read_only, ..before.clone() };
        if same_login {
            if before.saved && !draft.login.save {
                forget(&before);
                row.saved = false;
            }
        } else {
            let way = way_from(&row.path, &draft.login, Some(&before))?;
            // 예전 아이디로 접속해 있으면 새 아이디로 접속할 수 없다.
            let _ = self.hang_up(&before);
            // 다른 서버면 믿을지부터 다시 묻는다.
            let spots = Spot::of(&row.path).zip(Spot::of(&before.path));
            let trust = before.trust.as_deref().filter(|_| spots.is_some_and(|(now, old)| now.is_same_server(&old)));
            live = self.try_out(&row.path, &way, trust, talk)?;
            row.trust = None;
            self.take_in(&mut row, &live)?;
            remember(&mut row, &way, draft.login.save, Some(&before))?;
        }
        self.store.set_connection(&row)?;
        self.reload()?;
        if !paths::same(&row.path, &before.path) {
            self.watcher.forget(&before.path);
        }
        if same_login {
            self.announce();
        } else {
            self.settle(&row, Ok(live))?;
        }
        self.view(id)
    }

    /// 로그인 창에서 적은 것으로 접속한다.
    pub fn log_in(&self, path: &Path, draft: LoginDraft, talk: &dyn Talk) -> Result<()> {
        let mut row = self.find(path).ok_or_else(unknown)?;
        let way = way_from(&row.path, &draft, None)?;
        let turn = self.turn(row.id);
        let _turn = turn.lock();
        let _ = self.hang_up(&row);
        let result = self.try_out(&row.path, &way, row.trust.as_deref(), talk);
        if result.as_ref().is_err_and(|e| e.code == ErrorCode::Cancelled) {
            return result.map(drop);
        }
        if let Ok(live) = &result {
            let before = row.clone();
            self.take_in(&mut row, live)?;
            remember(&mut row, &way, draft.save, Some(&before))?;
            self.store.set_connection(&row)?;
            self.reload()?;
        }
        self.settle(&row, result)
    }

    pub fn reconnect(&self, id: i64) -> Result<()> {
        let row = self.row(id)?;
        let _ = self.hang_up(&row);
        self.change(id, |state| (state.live, state.rejected) = (false, false));
        self.open(&row)
    }

    /// `busy`는 그 안의 파일을 아직 옮기는 중인지 알려 준다.
    pub fn disconnect(&self, id: i64, busy: &dyn Fn(&Path) -> bool) -> Result<()> {
        let row = self.row(id)?;
        if busy(&whole(&row.path)) {
            return Err(AppError::new(ErrorCode::InUse, "아직 옮기는 중인 파일이 있어 끊을 수 없습니다").at(&row.path));
        }
        self.hang_up(&row).map_err(|e| e.at(&row.path))?;
        self.change(id, |state| (state.broken, state.login) = (true, None));
        Ok(())
    }

    /// 목록에서 뺀다. 서버의 파일은 그대로고, 맡겨 둔 비밀번호는 지운다.
    pub fn remove(&self, id: i64) -> Result<()> {
        let row = self.row(id)?;
        let _ = self.hang_up(&row);
        self.store.remove_connection(id)?;
        forget(&row);
        self.states.lock().remove(&id);
        self.turns.lock().remove(&id);
        self.reload()?;
        self.watcher.forget(&row.path);
        self.announce();
        Ok(())
    }

    pub fn rename(&self, id: i64, label: &str) -> Result<()> {
        self.store.set_connection(&Registered { label: Some(label.to_string()), ..self.row(id)? })?;
        self.reload()?;
        self.announce();
        Ok(())
    }

    pub fn move_to(&self, id: i64, to: usize) -> Result<()> {
        self.store.move_connection(id, to)?;
        self.reload()?;
        self.announce();
        Ok(())
    }

    pub fn set_read_only(&self, id: i64, read_only: bool) -> Result<()> {
        self.store.set_connection(&Registered { read_only, ..self.row(id)? })?;
        self.reload()?;
        self.announce();
        Ok(())
    }

    // ── 끊기 ──────────────────────────────────────────────────

    /// 30분 동안 쓰지 않은 것을 끊는다. 옮기는 중인 곳은 쓰는 중으로 본다.
    pub fn tidy(&self, busy: &dyn Fn(&Path) -> bool) {
        // `for`에 바로 넣으면 다 돌 때까지 목록을 붙들고 있어, 그사이에 연결을 고치는 일과 서로 기다리게 된다.
        let rows = self.rows.read().clone();
        for row in rows {
            let idle = {
                let states = self.states.lock();
                let state = states.get(&row.id).filter(|state| state.live);
                state.is_some_and(|state| state.used.is_none_or(|used| used.elapsed() >= self.idle))
            };
            if !idle {
                continue;
            }
            // 끊지 못했으면 누군가 쓰고 있는 것이다.
            if busy(&whole(&row.path)) || self.hang_up(&row).is_err() {
                self.touch(row.id);
            } else {
                self.change(row.id, |state| state.login = None);
            }
        }
    }

    /// 앱을 닫을 때 모두 끊는다.
    pub fn close(&self) {
        let rows = self.rows.read().clone();
        let live: Vec<_> = rows.into_iter().filter(|row| self.is_live(row.id)).collect();
        let (done, finished) = mpsc::channel();
        for row in &live {
            let (done, watcher, path) = (done.clone(), self.watcher.clone(), row.path.clone());
            let server = self.states.lock().get(&row.id).and_then(|state| state.server.clone());
            thread::spawn(move || {
                if let Some(server) = server {
                    server.close();
                    let _ = done.send(());
                    return;
                }
                watcher.pause(&path);
                let _ = platform::share_of(&path).map(|share| platform::disconnect(&share));
                let _ = done.send(());
            });
        }
        let until = Instant::now() + FAREWELL;
        for _ in &live {
            if finished.recv_timeout(until.saturating_duration_since(Instant::now())).is_err() {
                break;
            }
        }
    }

    /// 접속을 끊는다. 실패하면 접속한 채로 둔다.
    fn hang_up(&self, row: &Registered) -> Result<()> {
        if !self.is_live(row.id) {
            return Ok(());
        }
        let server = self.states.lock().get_mut(&row.id).and_then(|state| state.server.take());
        if let Some(server) = server {
            server.close();
            self.change(row.id, |state| state.live = false);
            return Ok(());
        }
        // 폴더를 지켜보고 있으면 Windows가 끊어 주지 않는다.
        self.watcher.pause(&row.path);
        if let Err(e) = self.hang_up_share(&row.path, Some(row.id)) {
            self.watcher.resume(&row.path);
            return Err(e);
        }
        self.change(row.id, |state| state.live = false);
        Ok(())
    }

    /// 같은 공유 폴더를 쓰는 다른 연결이 있으면 그대로 둔다.
    fn hang_up_share(&self, path: &Path, except: Option<i64>) -> Result<()> {
        let Some(share) = platform::share_of(path) else { return Ok(()) };
        let rows = self.rows.read().clone();
        let shared = |row: &&Registered| {
            Some(row.id) != except
                && self.is_live(row.id)
                && platform::share_of(&row.path).is_some_and(|other| paths::same(&other, &share))
        };
        if rows.iter().any(|row| shared(&row)) {
            Ok(())
        } else {
            platform::disconnect(&share)
        }
    }

    // ── 안쪽 ──────────────────────────────────────────────────

    /// 이 경로가 들어 있는 연결. 겹치면 가장 안쪽 것이다.
    /// 서버에서는 등록한 폴더의 위로도 올라갈 수 있어서, 같은 서버에 등록한 것을 쓴다.
    fn find(&self, path: &Path) -> Option<Registered> {
        let rows = self.rows.read();
        let inside = rows.iter().filter(|row| paths::is_inside(path, &row.path));
        let found = inside.max_by_key(|row| paths::key(&row.path).len());
        let spot = if found.is_none() { Spot::of(path) } else { None };
        let same =
            |spot: Spot| rows.iter().find(|row| Spot::of(&row.path).is_some_and(|other| other.is_same_server(&spot)));
        found.or_else(|| spot.and_then(same)).cloned()
    }

    fn row(&self, id: i64) -> Result<Registered> {
        self.rows.read().iter().find(|row| row.id == id).cloned().ok_or_else(unknown)
    }

    fn view(&self, id: i64) -> Result<Connection> {
        self.list().into_iter().find(|connection| connection.id == id).ok_or_else(unknown)
    }

    fn reload(&self) -> Result<()> {
        *self.rows.write() = self.store.connections()?;
        Ok(())
    }

    fn announce(&self) {
        (self.announce)(self.list());
    }

    fn is_live(&self, id: i64) -> bool {
        self.states.lock().get(&id).is_some_and(|state| state.live)
    }

    /// 접속해 있으면 방금 쓴 것으로 적는다.
    fn touch(&self, id: i64) -> bool {
        match self.states.lock().get_mut(&id).filter(|state| state.live) {
            Some(state) => {
                state.used = Some(Instant::now());
                true
            }
            None => false,
        }
    }

    /// 화면에 보이는 것이 달라졌을 때만 알린다.
    fn change(&self, id: i64, change: impl FnOnce(&mut State)) {
        let changed = {
            let mut states = self.states.lock();
            let state = states.entry(id).or_default();
            let before = (state.live, state.broken, state.space);
            change(state);
            if !state.live {
                state.server = None;
            }
            before != (state.live, state.broken, state.space)
        };
        if changed {
            self.announce();
        }
    }

    /// 새로 적은 로그인으로 접속해 본다. 쓰지 않게 된 접속은 남겨 두지 않는다.
    fn try_out(&self, path: &Path, way: &Way, trust: Option<&str>, talk: &dyn Talk) -> Result<Live> {
        let opened = connect(path, way, trust, talk).and_then(|live| {
            if let Some(((joined, _), spot)) = live.as_ref().zip(Spot::of(path)) {
                let dir = if spot.path == "/" { &joined.home } else { &spot.path };
                joined.server.list(dir, &|| talk.cancelled())?;
            }
            Ok(live)
        });
        let result = opened.map_err(|e| e.at(path));
        let result = if talk.cancelled() { Err(AppError::cancelled()) } else { result };
        if result.is_err() {
            let _ = self.hang_up_share(path, None);
        }
        result
    }

    fn check_new(&self, path: &Path, except: Option<i64>) -> Result<()> {
        let taken = self.rows.read().iter().any(|row| Some(row.id) != except && paths::same(&row.path, path));
        if taken {
            Err(AppError::new(ErrorCode::AlreadyExists, "이미 등록한 주소입니다").at(path))
        } else {
            Ok(())
        }
    }

    fn turn(&self, id: i64) -> Arc<Mutex<()>> {
        self.turns.lock().entry(id).or_default().clone()
    }

    fn open(&self, row: &Registered) -> Result<()> {
        if self.touch(row.id) {
            return Ok(());
        }
        let turn = self.turn(row.id);
        let _turn = turn.lock();
        if self.touch(row.id) {
            return Ok(());
        }
        self.open_as(row, &Silent)
    }

    fn open_as(&self, row: &Registered, talk: &dyn Talk) -> Result<()> {
        let result = self.known_login(row).and_then(|way| connect(&row.path, &way, row.trust.as_deref(), talk));
        self.settle(row, result)
    }

    /// 묻지 않고 접속할 때 쓸 로그인. 없으면 `LoginNeeded`
    fn known_login(&self, row: &Registered) -> Result<Way> {
        let state = self.states.lock().get(&row.id).cloned().unwrap_or_default();
        if state.rejected {
            return Err(needs_login());
        }
        if paths::is_remote(&row.path) {
            if let Some(login) = state.login {
                return Ok(Way::Server(login));
            }
            let (user, key) = (row.user.clone().unwrap_or_default(), row.key_file.clone());
            let password = saved_password(row);
            if !user.is_empty() && password.is_none() && key.is_none() {
                return Err(needs_login());
            }
            return Ok(Way::Server(remote::Login { user, password, key, guest: row.guest }));
        }
        Ok(Way::Share(match &row.user {
            _ if row.guest => Login::Guest,
            None => Login::Windows,
            Some(name) => Login::User { name: name.clone(), password: saved_password(row).ok_or_else(needs_login)? },
        }))
    }

    /// 접속해 본 결과를 적는다.
    fn settle(&self, row: &Registered, result: Result<Live>) -> Result<()> {
        use ErrorCode::{LoginNeeded, LoginRefused, WrongPassword};
        let is_remote = paths::is_remote(&row.path);
        let (live, failed) = match result {
            Ok(live) => (live, None),
            Err(error) => (None, Some(error)),
        };
        let now = Some(Instant::now());
        // 서버의 남은 용량은 목록을 읽은 다음에 따로 묻는다.
        let measured = now.filter(|_| !is_remote);
        let space = if failed.is_none() && !is_remote { platform::space(&row.path) } else { None };
        let (server, login) = live.map(|(joined, login)| (joined.server, login)).unzip();
        self.change(row.id, |state| match failed.as_ref().map(|error| error.code) {
            None => *state = State { live: true, used: now, space, measured, server, login, ..State::default() },
            Some(LoginNeeded | WrongPassword | LoginRefused) => {
                (state.live, state.rejected, state.login) = (false, true, None);
            }
            Some(_) => (state.live, state.broken) = (false, true),
        });
        match failed {
            Some(error) => Err(error.at(&row.path)),
            None => {
                if !is_remote {
                    self.watcher.resume(&row.path);
                }
                Ok(())
            }
        }
    }
}

/// 파일을 옮기는 동안에는 연결한 곳도 디스크처럼 다룬다.
impl Volumes for Connections {
    /// 서버는 통째로 디스크 하나지만, 한 서버의 폴더를 여럿 등록했으면 접속은 저마다 따로다.
    fn of(&self, path: &Path) -> Volume {
        let Some(spot) = Spot::of(path) else { return platform::volume_of(path) };
        let root = self.find(path).map_or_else(|| spot.root().into(), |row| row.path);
        Volume { root, id: spot.root() }
    }

    fn server(&self, path: &Path) -> Result<(Arc<dyn Server>, String)> {
        self.server(path)
    }

    fn noticed(&self, path: &Path, error: AppError) -> AppError {
        self.noticed(path, error)
    }

    /// 끊겼으면 다시 접속해 본다. 옮기던 작업은 이어질 때까지 기다린다.
    fn alive(&self, volume: &Volume) -> bool {
        if paths::is_remote(&volume.root) {
            let Some(row) = self.find(&volume.root) else { return false };
            let live = self.states.lock().get(&row.id).and_then(|state| state.server.clone());
            let spot = Spot::of(&row.path);
            let asked = live.zip(spot).map(|(server, spot)| server.stat(&spot.path));
            if asked.is_some_and(|asked| !asked.is_err_and(|error| error.code == ErrorCode::Disconnected)) {
                return true;
            }
            self.change(row.id, |state| (state.live, state.broken) = (false, true));
            let turn = self.turn(row.id);
            let _turn = turn.lock();
            let since = Instant::now();
            return self.touch(row.id) || self.open_as(&row, &Until(&|| since.elapsed() > KNOCK)).is_ok();
        }
        if platform::volume_alive(volume) {
            return true;
        }
        let share = platform::share_of(&volume.root);
        let same = |row: &&Registered| {
            let theirs = platform::share_of(&row.path);
            share.as_ref().zip(theirs).is_some_and(|(ours, theirs)| paths::same(ours, &theirs))
        };
        let rows: Vec<Registered> = self.rows.read().iter().filter(same).cloned().collect();
        let opens = |row: &Registered| {
            self.change(row.id, |state| (state.live, state.broken) = (false, true));
            self.open(row).is_ok()
        };
        rows.iter().any(opens) && platform::volume_alive(volume)
    }
}

/// 서버에서는 등록한 폴더의 밖도 쓸 수 있어서, 쓰는 중인지는 서버 전체로 본다.
fn whole(path: &Path) -> PathBuf {
    Spot::of(path).map_or_else(|| path.to_path_buf(), |spot| spot.root().into())
}

/// 접속한다. 공유 폴더면 그 폴더가 정말 열리는지까지 본다. 서버의 폴더는 여는 쪽에서 본다.
fn connect(path: &Path, way: &Way, trust: Option<&str>, talk: &dyn Talk) -> Result<Live> {
    use ErrorCode::{AccessDenied, LoginNeeded, LoginRefused, WrongPassword};
    let login = match way {
        Way::Share(login) => login,
        Way::Server(login) => {
            let spot = Spot::of(path).ok_or_else(unknown)?;
            return remote::join(&spot, login, trust, talk).map(|joined| Some((joined, login.clone())));
        }
    };
    let share = platform::share_of(path).ok_or_else(unknown)?;
    let opens = || match paths::server(path) {
        Some(server) => platform::network(server, &mut |_| false),
        None => fs::read_dir(path).map(drop).map_err(AppError::from),
    };
    platform::connect(&share, login).and_then(|()| opens()).map_err(|mut error| {
        // 지금 Windows에 로그인한 사람으로는 볼 수 없으니 아이디를 물어봐야 한다.
        if matches!(login, Login::Windows) && matches!(error.code, AccessDenied | WrongPassword | LoginRefused) {
            error.code = LoginNeeded;
        }
        error
    })?;
    Ok(None)
}

fn key_from(draft: &LoginDraft) -> Option<PathBuf> {
    draft.key.as_deref().filter(|key| !key.trim().is_empty() && !draft.guest).map(paths::expand)
}

fn way_from(path: &Path, draft: &LoginDraft, before: Option<&Registered>) -> Result<Way> {
    if !paths::is_remote(path) {
        return login_from(draft, before).map(Way::Share);
    }
    let (user, key, guest) = (draft.user.trim().to_string(), key_from(draft), draft.guest);
    if guest {
        return Ok(Way::Server(remote::Login { guest, ..Default::default() }));
    }
    let is_same = |before: &&Registered| before.user.as_deref() == Some(&user) && before.key_file == key;
    let password = draft.password.clone().or_else(|| before.filter(is_same).and_then(saved_password));
    // 키에는 암호가 없기도 하다.
    if !user.is_empty() && password.is_none() && key.is_none() {
        return Err(needs_login());
    }
    Ok(Way::Server(remote::Login { user, password, key, guest }))
}

/// `before`는 고치기 전의 연결이다. 비밀번호를 새로 적지 않았으면 저장해 둔 것을 쓴다.
fn login_from(draft: &LoginDraft, before: Option<&Registered>) -> Result<Login> {
    let name = draft.user.trim();
    if draft.guest {
        return Ok(Login::Guest);
    }
    if name.is_empty() {
        return Ok(Login::Windows);
    }
    let kept = || before.filter(|before| before.user.as_deref() == Some(name)).and_then(saved_password);
    let password = draft.password.clone().or_else(kept).ok_or_else(needs_login)?;
    Ok(Login::User { name: name.to_string(), password })
}

fn saved_password(row: &Registered) -> Option<crate::secret::Secret> {
    if row.saved {
        platform::saved_password(&paths::key(&row.path))
    } else {
        None
    }
}

fn forget(row: &Registered) {
    if row.saved {
        platform::forget_password(&paths::key(&row.path));
    }
}

/// 들어간 로그인을 적어 둔다. 비밀번호는 저장하기로 했을 때만 맡긴다.
fn remember(row: &mut Registered, way: &Way, save: bool, before: Option<&Registered>) -> Result<()> {
    if let Some(before) = before {
        forget(before);
    }
    let (user, password, guest) = match way {
        Way::Share(Login::Windows) => (None, None, false),
        Way::Share(Login::Guest) => (None, None, true),
        Way::Share(Login::User { name, password }) => (Some(name), Some(password), false),
        Way::Server(login) => (Some(&login.user).filter(|user| !user.is_empty()), login.password.as_ref(), login.guest),
    };
    row.key_file = match way {
        Way::Share(_) => None,
        Way::Server(login) => login.key.clone(),
    };
    (row.user, row.guest, row.saved) = (user.cloned(), guest, false);
    if let Some((user, password)) = user.zip(password).filter(|_| save) {
        platform::save_password(&paths::key(&row.path), user, password)?;
        row.saved = true;
    }
    Ok(())
}

/// 등록할 경로. 웹 주소는 WebDAV 폴더로 본다.
fn address_path(address: &str) -> Result<PathBuf> {
    let odd = || AppError::new(ErrorCode::InvalidName, "연결할 수 있는 주소가 아닙니다");
    match read_address(address, true).ok_or_else(odd)? {
        Address { kind: AddressKind::Website, .. } => {
            let (spot, _) = read_server(address.trim().trim_matches('"').trim()).ok_or_else(odd)?;
            Ok(spot.text().into())
        }
        Address { path, .. } => Ok(path.into()),
    }
}

/// `sftp://minji@nas:2222/a%20b`를 서버 안의 자리와 아이디로 나눈다.
fn read_server(text: &str) -> Option<(Spot, Option<String>)> {
    let (scheme, rest) = text.split_once("://")?;
    let scheme = match scheme.to_ascii_lowercase().as_str() {
        "sftp" | "ssh" | "scp" => "sftp",
        "ftp" => "ftp",
        "ftps" => "ftps",
        "http" | "dav" | "webdav" => "http",
        "https" | "davs" | "webdavs" => "https",
        _ => return None,
    };
    let (host, folder) = rest.split_once('/').unwrap_or((rest, ""));
    // `아이디:비밀번호`까지 적은 주소여도 비밀번호는 쓰지 않는다. 주소는 화면에 그대로 보인다.
    let (user, host) = match host.rsplit_once('@') {
        Some((user, host)) => (user.split(':').next(), host),
        None => (None, host),
    };
    // 웹 주소의 `?` 뒤는 폴더가 아니다.
    let folder = if scheme.starts_with("http") { folder.split(['?', '#']).next().unwrap_or(folder) } else { folder };
    let spot = Spot::read(&format!("{scheme}://{host}/{}", percent_decode(folder)))?;
    Some((spot, user.map(percent_decode).filter(|user| !user.is_empty())))
}

/// 입력한 글자가 주소인지 알아낸다. 접속하지는 않는다.
/// `loose`면 `192.168.0.10\자료`처럼 앞의 `\\`를 빼고 적은 것도 받는다. 주소만 적는 칸에서 쓴다.
pub fn read_address(text: &str, loose: bool) -> Option<Address> {
    let text = text.trim().trim_matches('"').trim();
    let share = |path: PathBuf, user: Option<String>| {
        platform::share_of(&path)?;
        let name = paths::address_name(&path);
        // Windows는 공유 폴더의 맨 위를 `\\서버\폴더\`로 적는다.
        let path = paths::display(&path).trim_end_matches('\\').to_string();
        Some(Address { kind: AddressKind::Share, path, name, user })
    };
    let Some((scheme, rest)) = text.split_once("://") else {
        let bare = loose && !text.is_empty() && !text.contains(':') && !text.starts_with(['\\', '/', '~', '%', '.']);
        return share(platform::expand(&if bare { format!(r"\\{text}") } else { text.to_string() }), None);
    };
    let (host, folder) = rest.split_once('/').unwrap_or((rest, ""));
    // `아이디:비밀번호`까지 적은 주소여도 비밀번호는 쓰지 않는다. 주소는 화면에 그대로 보인다.
    let (user, host) = match host.rsplit_once('@') {
        Some((user, host)) => (user.split(':').next(), host),
        None => (None, host),
    };
    let user = user.map(percent_decode).filter(|user| !user.is_empty());
    let scheme = scheme.to_ascii_lowercase();
    if matches!(scheme.as_str(), "smb" | "cifs" | "file") {
        let host = host.split(':').next().filter(|host| !host.is_empty())?;
        let folder = percent_decode(folder).replace('/', r"\");
        return share(platform::expand(&format!(r"\\{host}\{folder}")), user);
    }
    let (spot, user) = read_server(text)?;
    let kind = match scheme.as_str() {
        "http" | "https" => AddressKind::Website,
        _ => match spot.scheme {
            Scheme::Sftp => AddressKind::Sftp,
            Scheme::Ftp | Scheme::Ftps => AddressKind::Ftp,
            Scheme::Http | Scheme::Https => AddressKind::Dav,
        },
    };
    // 웹사이트는 적은 그대로 브라우저에 넘긴다.
    let path = if kind == AddressKind::Website { text.to_string() } else { spot.text() };
    Some(Address { kind, path, name: paths::address_name(&PathBuf::from(spot.text())), user })
}

pub fn percent_decode(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = (*first == b'%').then(|| tail.get(..2)).flatten();
        let code = code.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests;

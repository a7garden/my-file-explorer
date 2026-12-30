//! 서버와 주고받는 일.
//!
//! 디스크 사이에서 옮길 때와 같은 약속을 지킨다. 다 적은 뒤에야 제 이름을 갖고, 이미 있는 것은 묻지 않고 바꾸지 않으며,
//! 옮길 때의 원본은 옮긴 것이 온전할 때만 지운다. 서버에는 휴지통이 없어서 서버에서 한 일은 대부분 되돌릴 수 없다.

use super::{
    engine::{Engine, Flow, Job},
    history::Action,
    look::ask,
    partial_path,
    plan::{Item, Mode, Node, NodeKind, Pair, Target},
    transfer,
};
use crate::{
    error::{AppError, At, ErrorCode, Result},
    listing::millis,
    paths, platform,
    remote::{self, Server, Spot},
};
use parking_lot::Mutex;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, UNIX_EPOCH},
};

/// 파일의 크기와 고친 때. 옮기는 동안 원본이 바뀌었는지 볼 때 쓴다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    size: u64,
    modified: i64,
}

/// 파일 하나를 주고받다가 끊겨도 이어서 하려고 들고 있는 것
#[derive(Default)]
pub struct Going {
    /// 받는 중인 파일
    near: Option<PathBuf>,
    /// 올리는 중인 파일
    far: Option<PathBuf>,
    /// 바꾸기로 해서 잠시 옆으로 옮겨 둔 서버의 예전 파일
    aside: Option<PathBuf>,
    /// 주고받는 원본
    mark: Option<Mark>,
    /// 받는 중인 파일을 끊기지 않고 다 받았거나, 원본과 견주어 보았다
    is_sure: bool,
    /// 서버가 스스로 복사하지 못한다
    by_hand: bool,
    tries: u32,
}

/// 끊기는 바람에 서버에 남은 것. 다시 이어졌을 때 치운다.
pub struct Stray {
    path: PathBuf,
    /// 여기로 돌려놓아야 하는 예전 파일. 없으면 쓰다 만 것이라 지운다
    home: Option<PathBuf>,
}

impl Going {
    /// 다 옮긴 파일과 그때 원본의 모습
    pub fn sent<'a>(&self, node: &'a Node) -> Option<(&'a Node, Mark)> {
        self.mark.filter(|_| node.kind == NodeKind::File).map(|mark| (node, mark))
    }
}

pub type Strays = Mutex<Vec<Stray>>;

/// 서버에 있던 파일 가운데 옮기기를 마친 것과 그때의 모습
pub type Copied<'a> = Vec<(&'a Node, Mark)>;

/// 폴더 하나에 든 것
pub struct Tree {
    dirs: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
}

/// 내용을 읽으면서 진행 상황을 알린다. 그만두면 더 읽지 않는다.
struct Watched<'a> {
    file: BufReader<File>,
    tick: &'a mut (dyn FnMut(u64) -> bool + Send),
    done: u64,
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let size = self.file.read(buf)?;
        self.done += size as u64;
        if (self.tick)(self.done) {
            Ok(size)
        } else {
            Err(io::Error::other("그만두었습니다"))
        }
    }
}

fn not_whole(path: &Path) -> AppError {
    AppError::new(ErrorCode::VerifyFailed, "옮긴 크기가 원본과 다릅니다").at(path)
}

fn changed(path: &Path) -> AppError {
    AppError::new(ErrorCode::VerifyFailed, "옮기는 동안 원본이 바뀌어 그대로 두었습니다").at(path)
}

/// 링크면 그것이 가리키는 파일을 본다.
fn near_mark(path: &Path) -> Result<Mark> {
    let meta = fs::metadata(path).at(path)?;
    Ok(Mark { size: meta.len(), modified: millis(meta.modified()) })
}

/// 서버 안에서의 자리
fn place(path: &Path) -> String {
    Spot::of(path).map(|spot| spot.path).unwrap_or_default()
}

/// 고친 때를 원본과 맞춘다. 알려 주지 않는 서버면 받은 때로 둔다.
fn set_time(path: &Path, modified: i64) {
    if let Some(after) = u64::try_from(modified).ok().filter(|after| *after > 0) {
        let _ = platform::set_modified(path, UNIX_EPOCH + Duration::from_millis(after));
    }
}

/// 서버의 그 폴더 안에서 아직 다 되지 않은 파일의 이름. Nextcloud는 `.part`로 끝나는 이름을 받지 않고,
/// `~….tmp`는 그 서버와 맞추는 다른 컴퓨터가 내려받지 않는다.
fn far_partial(to: &Path) -> PathBuf {
    partial_path(to.parent().unwrap_or(to)).with_extension("tmp")
}

impl Engine {
    /// 서버에 한 가지를 시킨다. 끊겼는지는 적어 두고, 다시 접속하는 일은 `persist`가 맡는다.
    fn far<T>(&self, path: &Path, work: impl FnOnce(&dyn Server, &str) -> Result<T>) -> Result<T> {
        let (server, place) = self.volumes().server(path)?;
        work(&*server, &place).map_err(|error| {
            // 디스크에서 난 오류에는 이미 어디인지 적혀 있다.
            if error.path.is_some() {
                error
            } else {
                self.volumes().noticed(path, error.at(path))
            }
        })
    }

    fn far_mark(&self, path: &Path) -> Result<Mark> {
        self.far(path, |server, place| {
            let item = server.stat(place)?;
            Ok(Mark { size: item.size, modified: item.modified })
        })
    }

    // ── 하나씩 ────────────────────────────────────────────────

    /// 할 일 하나. 끊겼다가 다시 부르면 하던 데서 이어 한다.
    pub(super) fn far_node(
        &self,
        node: &Node,
        mode: Mode,
        going: &mut Going,
        log: &mut Vec<Action>,
        tick: &mut (dyn FnMut(u64) -> bool + Send),
    ) -> Result<Option<Action>> {
        let (from, to) = (&node.from, &node.to);
        let again = going.tries > 0;
        going.tries += 1;
        match node.kind {
            NodeKind::Dir => self.far_dir(to),
            NodeKind::Rename => {
                self.far_place(from, to, node.replace, again, going)?;
                Ok(Some(Action::Moved { from: from.clone(), to: to.clone() }))
            }
            NodeKind::File => {
                match (paths::is_remote(from), paths::is_remote(to)) {
                    (true, false) => log.extend(self.download(node, mode, going, tick)?),
                    (false, _) => self.upload(from, node, mode, going, tick)?,
                    (true, true) => self.pass_over(node, mode, going, tick)?,
                }
                Ok(Some(made(to, mode)))
            }
            NodeKind::Finish => {
                let mark = if paths::is_remote(from) { self.far_mark(from) } else { near_mark(from) };
                let trashed = match mark {
                    // 끊기는 바람에 답을 듣지 못했을 뿐 이미 지웠다.
                    Err(error) if error.code == ErrorCode::NotFound && again => None,
                    mark => {
                        let mark = mark?;
                        self.compare(from, to, tick)?;
                        match self.drop_source(from, mark) {
                            Err(error) if error.code == ErrorCode::NoRecycleBin => {
                                platform::remove_file(from).at(from)?;
                                None
                            }
                            done => done?,
                        }
                    }
                };
                Ok(Some(trashed.unwrap_or_else(|| Action::Fixed(to.clone()))))
            }
            NodeKind::Link => Err(AppError::unsupported("링크는 서버와 주고받을 수 없습니다").at(from)),
        }
    }

    /// 새로 만들었으면 그것을 돌려준다.
    fn far_dir(&self, to: &Path) -> Result<Option<Action>> {
        if !paths::is_remote(to) {
            if to.is_dir() {
                return Ok(None);
            }
            fs::create_dir(to).at(to)?;
            return Ok(Some(Action::Created(to.to_path_buf())));
        }
        self.far(to, |server, place| match server.make_dir(place) {
            Ok(()) => Ok(Some(Action::Fixed(to.to_path_buf()))),
            Err(error) if error.code == ErrorCode::AlreadyExists && server.stat(place)?.is_dir => Ok(None),
            Err(error) => Err(error),
        })
    }

    /// 서버 안에서 `from`을 `to` 자리에 놓는다. `replace`가 아니면 이미 있는 것을 건드리지 않는다.
    fn far_place(&self, from: &Path, to: &Path, replace: bool, again: bool, going: &mut Going) -> Result<()> {
        let target = place(to);
        self.far(from, |server, source| {
            match server.rename(source, &target) {
                Err(error) if error.code == ErrorCode::AlreadyExists && replace && going.aside.is_none() => {}
                // 끊기는 바람에 답만 듣지 못했고 이미 옮겨져 있다.
                Err(error) if error.code == ErrorCode::NotFound && again && server.stat(&target).is_ok() => {
                    return self.drop_aside(server, going);
                }
                Err(error) => return Err(error),
                Ok(()) => return self.drop_aside(server, going),
            }
            // 예전 것은 새것이 자리를 잡을 때까지 옆에 둔다.
            let aside = far_partial(to);
            let away = place(&aside);
            going.aside = Some(aside);
            if let Err(error) = server.rename(&target, &away) {
                if error.code != ErrorCode::Disconnected {
                    going.aside = None;
                }
                return Err(error);
            }
            server.rename(source, &target)?;
            self.drop_aside(server, going)
        })
    }

    fn drop_aside(&self, server: &dyn Server, going: &mut Going) -> Result<()> {
        if let Some(aside) = going.aside.take() {
            let _ = server.remove_file(&place(&aside));
        }
        Ok(())
    }

    /// 서버의 파일을 `path`에 받는다. 받던 것이 있으면 이어서 받는다.
    fn fetch(&self, from: &Path, path: &Path, mark: Mark, tick: &mut dyn FnMut(u64) -> bool) -> Result<File> {
        let mut file = OpenOptions::new().create(true).truncate(false).write(true).open(path).at(path)?;
        let mut done = file.metadata().at(path)?.len();
        if done > mark.size {
            file.set_len(0).at(path)?;
            done = 0;
        }
        file.seek(SeekFrom::Start(done)).at(path)?;
        if done < mark.size || mark.size == 0 {
            self.far(from, |server, place| {
                server.read(place, done, &mut |part| {
                    file.write_all(part).at(path)?;
                    done += part.len() as u64;
                    if tick(done) {
                        Ok(())
                    } else {
                        Err(AppError::cancelled())
                    }
                })
            })?;
        }
        if done == mark.size {
            Ok(file)
        } else {
            // 이어 받아서 어긋났을 수 있으니 다음에는 처음부터 받는다.
            let _ = file.set_len(0);
            Err(not_whole(from))
        }
    }

    /// 곧 원본을 지울 것이면, 이어 받은 것은 처음부터 끝까지 견주어 보고 다르면 새로 받는다.
    /// 크기가 같아도 끊긴 동안 앞부분이 상했을 수 있다.
    fn fetch_whole(
        &self,
        from: &Path,
        path: &Path,
        mode: Mode,
        going: &mut Going,
        tick: &mut dyn FnMut(u64) -> bool,
    ) -> Result<File> {
        let mark = going.mark.unwrap_or(Mark { size: 0, modified: 0 });
        let is_resumed = fs::metadata(path).is_ok_and(|meta| meta.len() > 0);
        let mut file = self.fetch(from, path, mark, tick)?;
        if mode == Mode::Move && is_resumed && !going.is_sure {
            match self.compare(from, path, &mut |_| tick(mark.size + 1)) {
                Err(error) if error.code == ErrorCode::VerifyFailed => {
                    file.set_len(0).at(path)?;
                    file = self.fetch(from, path, mark, tick)?;
                }
                told => told?,
            }
        }
        going.is_sure = true;
        Ok(file)
    }

    /// 원본의 모습을 적어 둔다. 끊긴 사이에 바뀌었으면 하던 것을 버린다.
    fn begin_with(&self, now: Mark, going: &mut Going) -> bool {
        let is_same = going.mark.is_none_or(|before| before == now);
        going.mark = Some(now);
        is_same
    }

    fn drop_near(&self, going: &mut Going) {
        going.is_sure = false;
        going.near.take().iter().for_each(|path| transfer::throw(path));
    }

    fn download(
        &self,
        node: &Node,
        mode: Mode,
        going: &mut Going,
        tick: &mut (dyn FnMut(u64) -> bool + Send),
    ) -> Result<Option<Action>> {
        let (from, to) = (&node.from, &node.to);
        let mark = self.far_mark(from)?;
        if !self.begin_with(mark, going) {
            self.drop_near(going);
        }
        let path = going.near.get_or_insert_with(|| partial_path(to.parent().unwrap_or(to))).clone();
        let file = self.fetch_whole(from, &path, mode, going, tick)?;
        // 서버의 것을 지울 때는 전원이 꺼져도 남도록 디스크에 다 쓰게 한다.
        if mode == Mode::Move {
            file.sync_all().at(&path)?;
        }
        drop(file);
        set_time(&path, mark.modified);
        let replaced = transfer::settle(&path, to, node.replace)?;
        going.near = None;
        Ok(replaced)
    }

    /// 이 컴퓨터의 `from`을 서버에 올린다.
    fn upload(
        &self,
        from: &Path,
        node: &Node,
        mode: Mode,
        going: &mut Going,
        tick: &mut (dyn FnMut(u64) -> bool + Send),
    ) -> Result<()> {
        let to = &node.to;
        let mark = near_mark(from)?;
        let is_same = self.begin_with(mark, going);
        let has_begun = going.far.is_some() && is_same;
        let path = going.far.get_or_insert_with(|| far_partial(to)).clone();
        let is_resumed = self.far(&path, |server, place| {
            let mut sent = match has_begun.then(|| server.size(place)) {
                Some(Ok(size)) if size <= mark.size => server.resume_from(size),
                Some(Err(error)) if error.code == ErrorCode::Disconnected => return Err(error),
                _ => 0,
            };
            let mut put = |sent| {
                // 처음부터 다시 올릴 때, 있는 파일에 덮어쓰지 못하게 해 둔 서버도 있다.
                if has_begun && sent == 0 {
                    let _ = server.remove_file(place);
                }
                let mut file = File::open(from).at(from)?;
                file.seek(SeekFrom::Start(sent)).at(from)?;
                let file = BufReader::with_capacity(1 << 20, file);
                server.write(place, sent, mark.size, &mut Watched { file, tick: &mut *tick, done: sent })
            };
            if sent < mark.size || mark.size == 0 {
                match put(sent) {
                    Err(error) if sent > 0 && error.code == ErrorCode::Unsupported => {
                        sent = 0;
                        put(0)?;
                    }
                    told => told?,
                }
            }
            if server.size(place)? != mark.size {
                let _ = server.remove_file(place);
                return Err(not_whole(from));
            }
            server.set_modified(place, mark.modified);
            Ok(sent > 0)
        })?;
        // 곧 원본을 지울 것이면, 이어 올린 것은 처음부터 끝까지 견주어 보고 다르면 새로 올린다.
        if mode == Mode::Move && is_resumed {
            match self.compare(from, &path, &mut |_| tick(mark.size + 1)) {
                Err(error) if error.code == ErrorCode::VerifyFailed => {
                    let _ = self.far(&path, |server, place| server.remove_file(place));
                    going.far = None;
                    return self.upload(from, node, mode, going, tick);
                }
                told => told?,
            }
        }
        self.far_place(&path, to, node.replace, going.tries > 1, going)?;
        going.far = None;
        Ok(())
    }

    /// 서버에서 서버로 복사한다. 같은 서버가 스스로 할 수 있으면 맡기고, 아니면 이 컴퓨터를 거친다.
    fn pass_over(
        &self,
        node: &Node,
        mode: Mode,
        going: &mut Going,
        tick: &mut (dyn FnMut(u64) -> bool + Send),
    ) -> Result<()> {
        let (from, to) = (&node.from, &node.to);
        let mark = self.far_mark(from)?;
        let is_same = self.begin_with(mark, going);
        if !going.by_hand && self.volumes().of(from) == self.volumes().of(to) {
            let path = going.far.get_or_insert_with(|| far_partial(to)).clone();
            let place = place(&path);
            let tick = RefCell::new(&mut *tick);
            let done = self.far(from, |server, source| {
                // 처음이면 지은 이름이라 아무것도 없다.
                if let Some(Ok(size)) = (going.tries > 1).then(|| server.size(&place)) {
                    if size == mark.size && is_same {
                        return Ok(true);
                    }
                    server.remove_file(&place)?;
                }
                let quit = || !(tick.borrow_mut())(0);
                server.copy(source, &place, &quit).transpose().map(|done| done.is_some())
            })?;
            if done {
                if self.far_mark(&path)?.size != mark.size {
                    return Err(not_whole(from));
                }
                self.far_place(&path, to, node.replace, going.tries > 1, going)?;
                going.far = None;
                return Ok(());
            }
            going.by_hand = true;
            going.far = None;
        }
        if !is_same {
            self.drop_near(going);
        }
        let path = going.near.get_or_insert_with(|| partial_path(&std::env::temp_dir())).clone();
        drop(self.fetch_whole(from, &path, mode, going, &mut |done| tick(done / 2))?);
        set_time(&path, mark.modified);
        // 올릴 때는 받아 둔 파일이 원본이 된다. 서버에 있는 원본의 모습은 다시 적어 둔다.
        let near = near_mark(&path)?;
        going.mark = Some(near);
        let half = mark.size / 2;
        let sent = self.upload(&path, node, mode, going, &mut |done| tick(half + done / 2));
        going.mark = Some(mark);
        sent?;
        self.drop_near(going);
        Ok(())
    }

    /// 그만두었거나 하지 못했을 때, 쓰다 만 것을 치우고 옆에 둔 것을 제자리에 돌려놓는다.
    pub(super) fn drop_going(&self, node: &Node, going: &mut Going) {
        going.near.take().iter().for_each(|path| transfer::throw(path));
        let aside = going.aside.take().map(|path| Stray { path, home: Some(node.to.clone()) });
        let unfinished = going.far.take().map(|path| Stray { path, home: None });
        self.strays().lock().extend(aside.into_iter().chain(unfinished));
        self.sweep_far(&node.to);
    }

    /// 끊기는 바람에 그 서버에 남겨 둔 것을 치운다. 아직 끊겨 있으면 다음을 기다린다.
    pub fn sweep_far(&self, on: &Path) {
        if self.strays().lock().is_empty() {
            return;
        }
        let volume = self.volumes().of(on);
        let here: Vec<Stray> = {
            let mut strays = self.strays().lock();
            let (here, rest) = strays.drain(..).partition(|one| self.volumes().of(&one.path) == volume);
            *strays = rest;
            here
        };
        let mut here = here.into_iter();
        while let Some(stray) = here.next() {
            // 그사이에 같은 이름이 생겼으면 둘 다 남긴다. 어느 쪽이 필요한 것인지는 알 수 없다.
            let done = self.far(&stray.path, |server, from| match &stray.home {
                Some(home) => server.rename(from, &place(home)),
                None => server.remove_file(from),
            });
            if is_gone(&done) {
                self.strays().lock().extend([stray].into_iter().chain(here));
                return;
            }
        }
    }

    // ── 원본 지우기 ───────────────────────────────────────────

    /// 옮긴 것이 원본과 같은지 처음부터 끝까지 읽어 본다.
    fn compare(&self, from: &Path, to: &Path, tick: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        let mut held = None;
        // 둘 다 서버에 있으면 하나를 받아서 견준다.
        let (near, far) = match (paths::is_remote(from), paths::is_remote(to)) {
            (true, true) => {
                let path = partial_path(&std::env::temp_dir());
                let taken = self.far_mark(from).and_then(|mark| self.fetch(from, &path, mark, &mut |_| tick(0)));
                held = Some(path.clone());
                if let Err(error) = taken {
                    transfer::throw(&path);
                    return Err(error);
                }
                (path, to)
            }
            (true, false) => (to.to_path_buf(), from),
            _ => (from.to_path_buf(), to),
        };
        let same = self.far(far, |server, place| {
            let mut file = BufReader::with_capacity(1 << 20, File::open(&near).at(&near)?);
            let (mut mine, mut done, mut is_same) = (Vec::new(), 0, true);
            server.read(place, 0, &mut |part| {
                mine.resize(part.len(), 0);
                is_same = is_same && file.read_exact(&mut mine).is_ok() && mine == part;
                done += part.len() as u64;
                if tick(done) {
                    Ok(())
                } else {
                    Err(AppError::cancelled())
                }
            })?;
            Ok(is_same && file.read(&mut [0]).at(&near)? == 0)
        });
        held.iter().for_each(|path| transfer::throw(path));
        match same {
            Ok(true) => Ok(()),
            Ok(false) => Err(AppError::new(ErrorCode::VerifyFailed, "복사한 내용이 원본과 다릅니다").at(from)),
            Err(error) => Err(error),
        }
    }

    /// 다 옮긴 원본을 지운다. 이 컴퓨터의 것은 휴지통으로 보낸다. `mark`는 옮길 때의 모습이다.
    fn drop_source(&self, from: &Path, mark: Mark) -> Result<Option<Action>> {
        if !paths::is_remote(from) {
            if near_mark(from)? != mark {
                return Err(changed(from));
            }
            return transfer::trash(from).map(Some);
        }
        match self.far_mark(from) {
            Ok(now) if now != mark => return Err(changed(from)),
            Ok(_) => {}
            // 끊기는 바람에 답을 듣지 못했을 뿐 이미 지웠다.
            Err(error) if error.code == ErrorCode::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
        self.far(from, |server, place| server.remove_file(place))?;
        Ok(None)
    }

    /// 휴지통이 없는 디스크의 원본. 올린 것을 다시 읽어 보고 같을 때만 지운다.
    fn drop_for_good(&self, node: &Node, mark: Mark, tick: &mut dyn FnMut(u64) -> bool) -> Result<()> {
        self.compare(&node.from, &node.to, tick)?;
        if near_mark(&node.from)? != mark {
            return Err(changed(&node.from));
        }
        platform::remove_file(&node.from).at(&node.from)
    }

    /// 원본을 지워도 되는 것만 고른다. 끊기는 동안 먼저 옮긴 것까지 상했을 수 있어서, 그럴 만한 것은 다시 본다.
    pub(super) fn far_make_sure<'a>(&self, job: &Job, copied: &Copied<'a>) -> Result<Copied<'a>, Flow> {
        let was_pulled = job.interrupted.load(Ordering::Relaxed);
        let was_cut = job.was_cut.load(Ordering::Relaxed);
        let check = |node: &Node, mark: Mark, tick: &mut dyn FnMut(u64) -> bool| {
            // 디스크가 빠졌으면 다 적었다고 한 것도 적히지 않았을 수 있다.
            if was_pulled {
                return self.compare(&node.from, &node.to, tick);
            }
            // 서버가 다시 켜졌으면 방금 받은 것을 잃었을 수 있다.
            let is_whole = !was_cut
                || !paths::is_remote(&node.to)
                || self.far(&node.to, |server, place| server.size(place))? == mark.size;
            is_whole.then_some(()).ok_or_else(|| not_whole(&node.from))
        };
        job.view.lock().verifying = was_pulled;
        let mut sure = Copied::new();
        for (node, mark) in copied {
            let before = job.meter.lock().done;
            let mut tick = |done: u64| {
                self.progress(job, before + done);
                self.checkpoint(job).is_ok()
            };
            match self.persist(job, || check(node, *mark, &mut tick)) {
                Ok(()) => sure.push((*node, *mark)),
                Err(Flow::Failed(error)) => {
                    self.fail(job, &node.from, error);
                    let to = Target::Exactly(node.to.clone());
                    self.try_later(job, Pair { from: node.from.clone(), to, finish: true });
                }
                Err(flow) => return Err(flow),
            }
        }
        job.view.lock().verifying = false;
        Ok(sure)
    }

    /// 옮기기의 뒷일. `copied`는 모두 온전하므로 그 원본을 지운다.
    pub(super) fn far_finish(
        &self,
        job: &Job,
        item: &Item,
        copied: &Copied,
        complete: bool,
        actions: &mut Vec<Action>,
    ) -> Result<(), Flow> {
        // 폴더째 옮겼으면 휴지통에도 폴더째 넣는다. 그래야 휴지통에서 하나로 보인다.
        let is_whole = complete
            && !paths::is_remote(&item.from)
            && item.nodes.iter().all(|node| matches!(node.kind, NodeKind::File | NodeKind::Dir))
            && is_all(&item.from, copied);
        if is_whole {
            // 휴지통이 없거나 열려 있는 파일이 있으면 폴더째로는 보내지지 않는다. 그때는 파일마다 한다.
            if let Ok(trashed) = transfer::trash(&item.from) {
                actions.push(trashed);
                return Ok(());
            }
        }
        let mut stopped = None;
        for (node, mark) in copied {
            let mut tick = |_| self.checkpoint(job).is_ok();
            let done = self.persist(job, || match self.drop_source(&node.from, *mark) {
                Err(error) if error.code == ErrorCode::NoRecycleBin => {
                    self.drop_for_good(node, *mark, &mut tick).map(|()| None)
                }
                done => done,
            });
            match done {
                Ok(trashed) => actions.extend(trashed),
                Err(Flow::Failed(error)) => {
                    self.fail(job, &node.from, error);
                    let to = Target::Exactly(node.to.clone());
                    self.try_later(job, Pair { from: node.from.clone(), to, finish: true });
                }
                Err(Flow::Cancelled) => {
                    stopped = Some(Flow::Cancelled);
                    break;
                }
            }
        }
        self.drop_dirs(job, item);
        stopped.map_or(Ok(()), Err)
    }

    /// 비어 있는 원본 폴더만 지운다. 남긴 파일이 있으면 폴더도 남는다.
    pub(super) fn drop_dirs(&self, job: &Job, item: &Item) {
        for node in item.nodes.iter().rev().filter(|node| node.kind == NodeKind::Dir) {
            if paths::is_remote(&node.from) {
                let _ = self.persist(job, || self.far(&node.from, |server, place| server.remove_dir(place)));
            } else {
                let _ = platform::remove_dir(&node.from);
            }
        }
    }

    /// 옮기다가 그만두었다. 원본이 모두 그대로 있으므로 만든 것만 치운다.
    pub(super) fn far_roll_back(&self, copied: &Copied, new_dirs: &[&Node], log: &[Action]) {
        let files = copied.iter().map(|(node, _)| (*node, false));
        for (node, is_dir) in files.chain(new_dirs.iter().rev().map(|dir| (*dir, true))) {
            // 서버에 있던 것을 바꾸었으면 예전 것이 없어서, 새것까지 지우면 아무것도 남지 않는다.
            let done = match paths::is_remote(&node.to) {
                false if is_dir => platform::remove_dir(&node.to).map_err(AppError::from),
                false => platform::remove_file(&node.to).map_err(AppError::from),
                true if is_dir => self.far(&node.to, |server, place| server.remove_dir(place)),
                true if !node.replace => self.far(&node.to, |server, place| server.remove_file(place)),
                true => Ok(()),
            };
            // 끊긴 서버에 하나마다 접속해 보면 끝나지 않는다. 다 올라간 것이라 나중에 몰래 지우지도 않고 둔다.
            if is_gone(&done) {
                break;
            }
        }
        let mut bin = transfer::Bin::default();
        for action in log.iter().filter(|action| matches!(action, Action::Trashed { .. })) {
            let _ = transfer::restore(action, &mut bin);
        }
    }

    // ── 지우기 ────────────────────────────────────────────────

    /// 지울 것을 모두 적는다. 링크로 이어진 폴더에는 들어가지 않고 링크만 지운다.
    pub(super) fn far_tree(&self, job: &Job, path: &Path) -> Result<Tree, Flow> {
        self.persist(job, || {
            if paths::is_root(path) {
                return Err(AppError::unsupported("서버 전체는 지울 수 없습니다").at(path));
            }
            self.far(path, |server, place| {
                let item = server.stat(place)?;
                let mut tree = Tree { dirs: Vec::new(), files: Vec::new() };
                if !item.is_dir || item.is_link {
                    tree.files.push(path.to_path_buf());
                    return Ok(tree);
                }
                tree.dirs.push(path.to_path_buf());
                remote::walk(server, place, &|| self.cancelled(job), &mut |dir, items| {
                    let inner = dir[place.len()..].split('/').filter(|part| !part.is_empty());
                    let dir = inner.fold(path.to_path_buf(), |dir, part| paths::child(&dir, part));
                    for item in items {
                        let list = if item.is_dir && !item.is_link { &mut tree.dirs } else { &mut tree.files };
                        list.push(paths::child(&dir, &item.name));
                    }
                    true
                })?;
                Ok(tree)
            })
        })
    }

    /// 지울 수 없는 것이 있어도 나머지는 계속 지우고, 첫 이유를 알린다.
    pub(super) fn far_delete(&self, job: &Job, tree: &Tree, mut step: impl FnMut(bool)) -> Result<(), Flow> {
        let mut first_error = None;
        let mut remove = |path: &Path, is_dir: bool| {
            let done = self.persist(job, || {
                self.far(
                    path,
                    |server, place| if is_dir { server.remove_dir(place) } else { server.remove_file(place) },
                )
            });
            match done {
                // 이미 없으면 지운 것과 같다.
                Err(Flow::Failed(error)) if error.code != ErrorCode::NotFound => {
                    first_error.get_or_insert(error);
                    Ok(false)
                }
                Err(Flow::Cancelled) => Err(Flow::Cancelled),
                _ => Ok(true),
            }
        };
        for file in &tree.files {
            step(remove(file, false)?);
        }
        for dir in tree.dirs.iter().rev() {
            remove(dir, true)?;
        }
        first_error.map_or(Ok(()), |error| Err(Flow::Failed(error)))
    }

    // ── 바로 하는 일 ──────────────────────────────────────────

    pub(super) fn far_rename(&self, path: &Path, to: &Path) -> Result<()> {
        let place = place(to);
        ask(self.volumes(), path, |server, from| server.rename(from, &place)).map_err(|error| match error.code {
            ErrorCode::AlreadyExists => error.at(to),
            _ => error,
        })
    }

    /// `dir`에서 비어 있는 이름. 디스크에도 서버에도 쓴다.
    pub(super) fn free_in(&self, dir: &Path, name: &str, is_dir: bool) -> Result<PathBuf> {
        if !paths::is_remote(dir) {
            return Ok(paths::free_name(dir, name, is_dir, &|_| false));
        }
        let items = ask(self.volumes(), dir, |server, place| server.list(place, &|| false))?;
        let names: HashSet<String> = items.into_iter().map(|item| item.name).collect();
        Ok(paths::free_name(dir, name, is_dir, &|path| names.contains(&paths::file_name(path))))
    }

    /// 옮겼던 것을 돌려놓을 자리를 본다. 다른 것이 생겼으면 그대로 두고, 폴더가 없어졌으면 다시 만든다.
    pub(super) fn far_make_way(&self, to: &Path) -> Result<()> {
        self.far(to, |server, place| match server.stat(place) {
            Ok(_) => Err(AppError::new(ErrorCode::AlreadyExists, "원래 자리에 같은 이름이 있습니다")),
            Err(error) if error.code == ErrorCode::NotFound => {
                let ups = place.rmatch_indices('/').map(|(at, _)| &place[..at]).filter(|dir| !dir.is_empty());
                let is_gone = |dir: &&str| server.stat(dir).is_err_and(|error| error.code == ErrorCode::NotFound);
                let gone: Vec<&str> = ups.take_while(is_gone).collect();
                gone.iter().rev().try_for_each(|dir| server.make_dir(dir))
            }
            Err(error) => Err(error),
        })
    }

    pub(super) fn far_make_dir(&self, path: &Path) -> Result<()> {
        ask(self.volumes(), path, |server, place| server.make_dir(place))
    }

    pub(super) fn far_remove_dir(&self, path: &Path) -> Result<()> {
        ask(self.volumes(), path, |server, place| server.remove_dir(place))
    }

    /// 작은 파일을 새로 만든다. 다 적은 뒤에야 제 이름을 갖는다.
    pub(super) fn far_new_file(&self, dir: &Path, name: &str, content: &[u8]) -> Result<PathBuf> {
        let to = self.free_in(dir, name, false)?;
        let partial = far_partial(&to);
        let size = content.len() as u64;
        let made = ask(self.volumes(), &partial, |server, place| server.write(place, 0, size, &mut { content }))
            .and_then(|()| self.far_rename(&partial, &to));
        if made.is_err() {
            let _ = self.far(&partial, |server, place| server.remove_file(place));
        }
        made.map(|()| to)
    }
}

fn is_gone(done: &Result<()>) -> bool {
    done.as_ref().is_err_and(|error| error.code == ErrorCode::Disconnected)
}

/// 서버에 적은 것과 서버에서 옮겨 온 것은 되돌릴 수 없다. 받은 복사본은 버리기만 하면 된다.
fn made(to: &Path, mode: Mode) -> Action {
    if mode == Mode::Copy && !paths::is_remote(to) {
        Action::Created(to.to_path_buf())
    } else {
        Action::Fixed(to.to_path_buf())
    }
}

/// 거기에 지금 있는 것이 모두 옮긴 그대로인지. 건너뛴 것이나 그사이에 생긴 것이 하나라도 있으면 아니다.
fn is_all(top: &Path, copied: &Copied) -> bool {
    let marks: HashMap<&Path, Mark> = copied.iter().map(|(node, mark)| (node.from.as_path(), *mark)).collect();
    let mut pending = vec![top.to_path_buf()];
    while let Some(path) = pending.pop() {
        let Ok(meta) = path.symlink_metadata() else { return false };
        if meta.is_dir() {
            let Ok(items) = fs::read_dir(&path) else { return false };
            for item in items {
                let Ok(item) = item else { return false };
                pending.push(item.path());
            }
        } else if marks.get(path.as_path()).is_none_or(|mark| near_mark(&path).ok() != Some(*mark)) {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;

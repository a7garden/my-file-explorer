//! 압축 풀기와 압축하기. 푸는 자리는 늘 새로 만들고 그 안에만 적는다. 이미 있던 것은 건드리지 않는다.

use super::{
    engine::{Engine, Flow, Job, Spec, PER_FILE},
    history::Action,
    transfer,
};
use crate::{
    archive::{
        is_unread, names,
        pack::{Parcel, Progress},
        Contents, Entry, Key, Package, Top, REST,
    },
    error::{AppError, At, ErrorCode, Result},
    model::BundleExtras,
    paths, platform, project,
    secret::Secret,
};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Write},
    iter,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

/// 풀 압축 파일 하나
#[derive(Clone)]
pub struct Unpack {
    pub zip: PathBuf,
    /// 이 폴더 안에 푼다
    pub dest: PathBuf,
    /// 안에 든 것 가운데 이것들만 꺼낸다. 압축 파일 안의 자리를 폴더마다 나눠 적는다. 비어 있으면 모두 푼다
    only: Vec<Vec<String>>,
    /// 목록을 여는 데 쓴 비밀번호. 이름까지 잠근 것에만 필요하다
    secrets: Vec<Secret>,
    /// 잠긴 것에만 있다
    key: Option<Key>,
    files: u64,
    size: u64,
    /// 일부를 풀지 못해 다시 할 때 쓴다
    rest: Option<Rest>,
}

/// 전에 풀던 자리와 아직 풀지 못한 것
#[derive(Clone)]
struct Rest {
    base: PathBuf,
    skip: usize,
    /// 그때 만든 폴더. 이어서 거기에 넣는다
    folders: HashMap<String, PathBuf>,
    /// 그사이에 압축 파일을 다시 받았어도 맞는 것을 찾도록 이름으로 적어 둔다
    left: HashSet<Vec<String>>,
}

/// 안에 든 것 가운데 `only`에 든 것만 남긴다. Windows에서처럼 대문자와 소문자는 가리지 않는다.
fn pick(contents: &mut Contents, only: &[Vec<String>], zip: &Path) {
    let picks = Picks::new(only);
    let picked = |parts: &[String]| picks.of(parts).is_some();
    contents.entries.retain(|entry| picked(&entry.parts));
    // 손상되어 읽지 못한 데가 있으면, 고른 폴더에 든 것이 거기에도 있었을 수 있다.
    let is_folder =
        |entry: &Entry| entry.is_dir || picks.of(&entry.parts).is_some_and(|at| only[at].len() < entry.parts.len());
    let has_folder = contents.entries.iter().any(is_folder);
    let zip = paths::file_name(zip);
    contents.refused.retain(|(name, _)| match name.as_str() {
        name if name == REST || name == zip => has_folder,
        name => names::parts(name).is_ok_and(|parts| picked(&parts)),
    });
    contents.links = 0;
}

/// 고른 것을 자리로 바로 찾는 표. 든 것도 고른 것도 수만 개일 때가 있어 하나씩 견주지 않는다.
#[derive(Default)]
struct Picks(HashMap<String, usize>);

impl Picks {
    fn new(only: &[Vec<String>]) -> Self {
        let mut picks = HashMap::new();
        for (at, one) in only.iter().enumerate() {
            picks.entry(steps(one).last().unwrap_or_default()).or_insert(at);
        }
        Self(picks)
    }

    /// 이것이 몇 번째로 고른 것이거나 그 안에 든 것인지
    fn of(&self, parts: &[String]) -> Option<usize> {
        iter::once(String::new()).chain(steps(parts)).filter_map(|step| self.0.get(&step).copied()).min()
    }
}

/// 맨 위부터 여기까지 내려오는 자리들
fn steps(parts: &[String]) -> impl Iterator<Item = String> + '_ {
    parts.iter().scan(String::new(), |step, name| {
        step.push('/');
        step.push_str(&name.to_lowercase());
        Some(step.clone())
    })
}

impl Unpack {
    /// 풀기 전에 열어 본다. 잠긴 것은 `secrets`에 맞는 비밀번호가 있어야 하고, 없으면 여기서 멈춘다.
    /// 다른 문제는 여러 개를 풀 때 나머지까지 막지 않도록 그것을 풀 차례에 알린다.
    pub fn new(zip: PathBuf, dest: PathBuf, secrets: &[Secret]) -> Result<Self> {
        Self::some(zip, Vec::new(), dest, secrets)
    }

    /// 안에 든 것 가운데 `only`만 꺼낸다. 고른 것이 저마다 `dest`에 바로 놓인다.
    pub fn some(zip: PathBuf, only: Vec<Vec<String>>, dest: PathBuf, secrets: &[Secret]) -> Result<Self> {
        let secrets = secrets.to_vec();
        // 눌러 둔 tar는 다 풀어 보아야 무엇이 들었는지 안다. 잠긴 것이 없으니, 기다리게 하지 않고 풀 차례에 센다.
        if is_unread(&zip) {
            return Ok(Self { zip, dest, only, secrets, key: None, files: 0, size: 0, rest: None });
        }
        let looked = Package::open(&zip, &secrets).and_then(|(mut opened, mut contents)| {
            if !only.is_empty() {
                pick(&mut contents, &only, &zip);
            }
            Ok((opened.unlock(&contents, &secrets)?, contents))
        });
        let (key, contents) = match looked {
            Err(error) if error.code == ErrorCode::Locked => return Err(error),
            looked => looked.unwrap_or_default(),
        };
        let (files, size) = (contents.files(), contents.size());
        Ok(Self { zip, dest, only, secrets, key, files, size, rest: None })
    }

    /// 이미 열어 본 압축 파일에서 `only`를 꺼낸다. `size`는 파일의 수와 크기다.
    pub(super) fn known(
        zip: PathBuf,
        only: Vec<Vec<String>>,
        dest: PathBuf,
        (secrets, key): (Vec<Secret>, Option<Key>),
        (files, size): (u64, u64),
    ) -> Self {
        Self { zip, dest, only, secrets, key, files, size, rest: None }
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// 풀 것만 남긴다.
    fn narrow(&self, contents: &mut Contents) {
        if !self.only.is_empty() {
            pick(contents, &self.only, &self.zip);
        }
        if let Some(Rest { left, .. }) = &self.rest {
            contents.entries.retain(|entry| left.contains(&entry.parts));
        }
    }

    /// 다 풀지 않고 고른 것만 꺼내는지
    pub(super) fn is_part(&self) -> bool {
        !self.only.is_empty()
    }

    /// 고른 것의 수. 다 풀면 압축 파일 하나다
    pub(super) fn count(&self) -> usize {
        self.only.len().max(1)
    }

    /// 고른 것 가운데 첫 번째의 이름. 다 풀면 압축 파일의 이름이다
    pub(super) fn name(&self) -> String {
        self.only.first().and_then(|parts| parts.last().cloned()).unwrap_or_else(|| paths::file_name(&self.zip))
    }

    /// 진행을 알리지 않고 바로 푼다. 하나라도 풀지 못하면 그때까지 푼 것을 치운다. 풀어서 생긴 것을 돌려준다.
    pub(super) fn now(&self, quit: &dyn Fn() -> bool) -> Result<Vec<PathBuf>> {
        let (mut zip, mut contents) = Package::open_until(&self.zip, &self.secrets, quit)?;
        pick(&mut contents, &self.only, &self.zip);
        if let Some((name, error)) = contents.refused.pop() {
            return Err(error.at(self.zip.join(name)));
        }
        if platform::space(&self.dest).is_some_and(|space| space.free < contents.size()) {
            return Err(AppError::new(ErrorCode::DiskFull, "풀 자리가 모자랍니다").at(&self.dest));
        }
        let mut place = Place::new(self, &contents)?;
        zip.expect(contents.entries.iter());
        for entry in &contents.entries {
            place.put(&mut zip, entry, self.key.as_ref(), &mut |_| !quit()).inspect_err(|_| place.clear())?;
        }
        place.set_times();
        Ok(place.made().collect())
    }
}

/// 고른 것을 zip 하나로 만드는 일
#[derive(Clone)]
pub struct Pack {
    pub items: Vec<PathBuf>,
    pub dest: PathBuf,
    /// 만들 zip의 이름. 그사이에 같은 이름이 생겼으면 번호가 붙는다
    pub name: String,
    pub password: Option<Secret>,
}

/// 압축 파일 하나를 푸는 자리
struct Place {
    /// 푼 것을 놓는 폴더
    base: PathBuf,
    /// 골라서 꺼내는 것들. `base`에는 다른 것도 있으므로, 고른 것마다 비어 있는 이름으로 놓는다
    only: Vec<Vec<String>>,
    picks: Picks,
    /// `base`에 바로 놓은 것. 되돌릴 때 치운다
    tops: Vec<PathBuf>,
    /// 새로 만든 맨 위의 폴더. 파일 하나만 풀 때와 다시 풀 때는 없다
    root: Option<PathBuf>,
    is_again: bool,
    /// 맨 위의 폴더 이름은 이미 `base`에 들어 있어서 떼고 본다
    skip: usize,
    /// zip 안의 폴더가 놓인 자리. Windows는 대문자와 소문자만 다른 이름을 같은 폴더로 본다
    folders: HashMap<String, PathBuf>,
    made_folders: Vec<PathBuf>,
    made_files: Vec<PathBuf>,
    times: Vec<(PathBuf, SystemTime)>,
    /// 인터넷에서 받은 zip이면 푼 파일에도 그 표시를 남긴다
    origin: Option<u8>,
    small: Vec<u8>,
}

impl Place {
    fn new(order: &Unpack, contents: &Contents) -> Result<Self> {
        let mut place = Self {
            base: order.dest.clone(),
            only: order.only.clone(),
            picks: Picks::new(&order.only),
            tops: Vec::new(),
            root: None,
            is_again: order.rest.is_some(),
            skip: 0,
            folders: HashMap::new(),
            made_folders: Vec::new(),
            made_files: Vec::new(),
            times: Vec::new(),
            origin: platform::origin(&order.zip),
            small: Vec::new(),
        };
        if let Some(Rest { base, skip, folders, .. }) = &order.rest {
            fs::create_dir_all(base).at(base)?;
            place.base.clone_from(base);
            place.skip = *skip;
            place.folders.extend(folders.iter().filter(|(_, path)| path.is_dir()).map(|(k, v)| (k.clone(), v.clone())));
            return Ok(place);
        }
        if !order.only.is_empty() {
            return Ok(place);
        }
        let zip_name = paths::file_name(&order.zip);
        let name = match contents.top() {
            None | Some(Top::File(_)) => return Ok(place),
            Some(Top::Folder(name)) => {
                place.skip = 1;
                name.to_string()
            }
            Some(Top::Several) => paths::usable_name(names::stem(&zip_name)),
        };
        place.base = new_folder(&order.dest, &name)?;
        place.root = Some(place.base.clone());
        Ok(place)
    }

    /// 이 항목을 놓을 자리. 몇 번째로 고른 것에 든 것인지와, 거기에서부터의 이름
    fn spot<'a>(&self, entry: &'a Entry) -> (usize, &'a [String]) {
        let picked = self.picks.of(&entry.parts);
        let skip = picked.map_or(self.skip, |at| self.only[at].len().saturating_sub(1));
        (picked.unwrap_or(0), &entry.parts[skip.min(entry.parts.len())..])
    }

    /// 압축 파일 안의 폴더가 놓일 자리. 없으면 만든다.
    fn folder(&mut self, picked: usize, parts: &[String]) -> Result<PathBuf> {
        let (mut dir, mut key) = (self.base.clone(), picked.to_string());
        for (depth, name) in parts.iter().enumerate() {
            key.push('/');
            key.push_str(&name.to_lowercase());
            if let Some(known) = self.folders.get(&key) {
                dir.clone_from(known);
                continue;
            }
            if depth == 0 && !self.only.is_empty() {
                // 여기에는 다른 것도 있다. 같은 이름의 폴더가 있어도 거기에 섞지 않는다.
                dir = new_folder(&dir, name)?;
                self.made_folders.push(dir.clone());
                self.tops.push(dir.clone());
                self.folders.insert(key.clone(), dir.clone());
                continue;
            }
            let mut path = dir.join(name);
            match fs::create_dir(&path) {
                Ok(()) => self.made_folders.push(path.clone()),
                // 다시 풀 때는 전에 만든 폴더가 있다.
                Err(_) if path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) => {}
                // 같은 이름의 파일이 먼저 나왔다.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    path = new_folder(&dir, name)?;
                    self.made_folders.push(path.clone());
                }
                Err(error) => return Err(error).at(&path),
            }
            self.folders.insert(key.clone(), path.clone());
            dir = path;
        }
        Ok(dir)
    }

    /// 하나를 푼다. 다 풀어서 온전한 것을 확인한 다음에만 제 이름을 갖는다.
    fn put(
        &mut self,
        zip: &mut Package,
        entry: &Entry,
        key: Option<&Key>,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<()> {
        /// 이보다 작으면 메모리에서 다 풀어 본 다음 한 번에 적는다
        const SMALL: u64 = 1 << 20;
        let (picked, parts) = self.spot(entry);
        if entry.is_dir {
            let dir = self.folder(picked, parts)?;
            // 맨 위의 폴더는 방금 생긴 것으로 보여야 찾기 쉽다.
            if parts.len() > usize::from(!self.only.is_empty()) {
                self.times.extend(zip.modified(entry).map(|time| (dir, time)));
            }
            return Ok(());
        }
        let Some((name, above)) = parts.split_last() else { return Ok(()) };
        let dir = self.folder(picked, above)?;
        let origin = self.origin;
        let finish = |file: File, path: &Path, time: Option<SystemTime>| {
            // 표시를 적으면 날짜가 바뀌므로 날짜를 나중에 적는다. 표시나 날짜를 적을 수 없는 디스크도 있고, 못 적어도 파일은 온전하다.
            if let Some(origin) = origin {
                let _ = platform::set_origin(path, origin);
            }
            if let Some(time) = time {
                let _ = file.set_modified(time);
            }
        };
        let path = if entry.size <= SMALL {
            let mut data = std::mem::take(&mut self.small);
            data.clear();
            let done = zip.unpack(entry, key, &mut data, progress).and_then(|time| {
                let (mut file, path) = new_file(&dir, name)?;
                file.write_all(&data).inspect_err(|_| _ = platform::remove_file(&path)).at(&path)?;
                finish(file, &path, time);
                Ok(path)
            });
            self.small = data;
            done?
        } else {
            let made = transfer::create_file(&dir, name, |path| {
                let mut file = File::create_new(path).at(path)?;
                let time = zip.unpack(entry, key, &mut file, progress)?;
                finish(file, path, time);
                Ok(true)
            })?;
            made.unwrap_or_else(|| dir.join(name))
        };
        // 다시 풀 때 전에 만든 폴더에 채운 것은 그 폴더에 딸려 있다.
        if above.is_empty() && self.root.is_none() && !(self.is_again && self.only.is_empty()) {
            self.tops.push(path.clone());
        }
        self.made_files.push(path);
        Ok(())
    }

    /// 풀지 못한 것을 알릴 때 쓰는, 원래 놓였어야 할 자리
    fn target(&self, entry: &Entry) -> PathBuf {
        self.base.join(self.spot(entry).1.iter().collect::<PathBuf>())
    }

    /// 폴더에 파일을 넣으면 날짜가 바뀌므로 다 넣은 다음에 적는다.
    fn set_times(&self) {
        for (dir, time) in self.times.iter().rev() {
            let _ = platform::set_modified(dir, *time);
        }
    }

    /// 만든 것을 모두 치운다. 그사이에 다른 것이 들어온 폴더는 남긴다.
    fn clear(&self) {
        for file in &self.made_files {
            let _ = platform::remove_file(file);
        }
        for dir in self.made_folders.iter().rev().chain(&self.root) {
            let _ = platform::remove_dir(dir);
        }
    }

    /// 되돌릴 때 치울 것
    fn made(&self) -> impl Iterator<Item = PathBuf> + '_ {
        self.root.iter().chain(&self.tops).cloned()
    }
}

/// 압축 파일의 내용 탓에 풀지 못한 것인지. 이런 것은 다시 열어도 같아서, 이어서 풀던 것을 버리고 처음부터 다시 풀지 않는다.
fn is_content(code: ErrorCode) -> bool {
    matches!(code, ErrorCode::Other | ErrorCode::Unsupported | ErrorCode::Locked)
}

/// 비어 있는 이름으로 새 폴더를 만든다.
pub(super) fn new_folder(dir: &Path, name: &str) -> Result<PathBuf> {
    loop {
        let path = paths::free_name(dir, name, true, &|_| false);
        match fs::create_dir(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.at(&path).map(|()| path),
        }
    }
}

fn new_file(dir: &Path, name: &str) -> Result<(File, PathBuf)> {
    let mut path = dir.join(name);
    loop {
        match File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                path = paths::free_name(dir, name, false, &|_| false);
            }
            done => return done.at(&path).map(|file| (file, path)),
        }
    }
}

impl Engine {
    pub fn unpack(self: &Arc<Self>, window: &str, list: Vec<Unpack>) -> u64 {
        self.start(window, Spec::Unpack(list))
    }

    pub fn pack(self: &Arc<Self>, window: &str, order: Pack) -> u64 {
        self.start(window, Spec::Pack(order))
    }

    pub(super) fn run_unpack(&self, job: &Arc<Job>, list: &[Unpack], actions: &mut Vec<Action>) -> Result<(), Flow> {
        let mut sizes: Vec<_> = list.iter().map(|one| (one.files, one.size)).collect();
        let expect = |sizes: &[(u64, u64)]| {
            let sum = |sum: u64, (files, size): &(u64, u64)| sum.saturating_add(files * PER_FILE).saturating_add(*size);
            self.expect(job, sizes.iter().map(|(files, _)| files).sum(), sizes.iter().fold(0, sum));
        };
        expect(&sizes);
        self.wait_turn(job)?;
        // 끝까지 읽어 보아야 하는 것은 앞선 일이 끝난 다음에 센다.
        let mut is_counted = false;
        for (order, size) in list.iter().zip(&mut sizes).filter(|(order, _)| is_unread(&order.zip)) {
            // 열지 못한 까닭은 풀 차례에 알린다.
            if let Ok((_, mut contents)) = Package::open_until(&order.zip, &[], &|| self.checkpoint(job).is_err()) {
                order.narrow(&mut contents);
                *size = (contents.files(), contents.size());
            }
            self.checkpoint(job)?;
            is_counted = true;
        }
        if is_counted {
            expect(&sizes);
        }
        let (mut again, mut places) = (Vec::new(), Vec::new());
        for order in list {
            match self.unpack_one(job, order, &mut places) {
                Ok(left) => again.extend(left),
                Err(Flow::Failed(error)) => {
                    self.fail(job, &order.zip, error);
                    again.push(order.clone());
                }
                Err(Flow::Cancelled) => {
                    places.iter().rev().for_each(Place::clear);
                    return Err(Flow::Cancelled);
                }
            }
        }
        actions.extend(places.iter().flat_map(Place::made).map(Action::Created));
        *job.again.lock() = (!again.is_empty()).then_some(Spec::Unpack(again));
        Ok(())
    }

    /// 압축 파일 하나를 푼다. 푼 자리는 `places`의 끝에 넣고, 풀지 못한 것이 있으면 다시 할 것을 돌려준다.
    fn unpack_one(&self, job: &Job, order: &Unpack, places: &mut Vec<Place>) -> Result<Option<Unpack>, Flow> {
        let quit = || self.checkpoint(job).is_err();
        let (mut zip, mut contents) = self.persist(job, || Package::open_until(&order.zip, &order.secrets, &quit))?;
        order.narrow(&mut contents);
        if order.rest.is_none() {
            if contents.entries.is_empty() && contents.links == 0 && contents.refused.is_empty() {
                self.fail(job, &order.zip, AppError::other("비어 있는 압축 파일입니다"));
            }
            job.view.lock().links += contents.links;
            for (name, error) in std::mem::take(&mut contents.refused) {
                self.fail_as(job, &order.zip, name, error);
            }
        }
        let need = contents.size();
        let mut place = self.persist(job, || match platform::space(&order.dest) {
            Some(space) if space.free < need => {
                Err(AppError::new(ErrorCode::DiskFull, "풀 자리가 모자랍니다").at(&order.dest))
            }
            _ => Place::new(order, &contents),
        })?;
        zip.expect(contents.entries.iter());
        let mut left = Vec::new();
        let mut is_stale = false;
        for entry in &contents.entries {
            let before = job.meter.lock().done;
            let mut tick = |done| {
                self.progress(job, before + done);
                self.checkpoint(job).is_ok()
            };
            let mut is_again = false;
            let done = self.persist(job, || {
                // 디스크가 빠졌다가 돌아오면 전에 열어 둔 것으로는 읽을 수 없다.
                if std::mem::replace(&mut is_again, true) || is_stale {
                    zip.reopen()?;
                }
                let done = place.put(&mut zip, entry, order.key.as_ref(), &mut tick);
                is_stale = done.as_ref().is_err_and(|error| !is_content(error.code));
                done
            });
            match done {
                Ok(()) => job.view.lock().files_done += u64::from(!entry.is_dir),
                Err(Flow::Failed(error)) => {
                    self.fail(job, &place.target(entry), error);
                    left.push(entry);
                }
                Err(Flow::Cancelled) => {
                    places.push(place);
                    return Err(Flow::Cancelled);
                }
            }
            if !entry.is_dir {
                self.progress(job, before + PER_FILE + entry.size);
            }
        }
        // 하나도 풀지 못했으면 빈 폴더를 남기지 않고, 다시 할 때 처음부터 한다.
        let is_empty = place.made_files.is_empty() && place.made_folders.is_empty();
        if is_empty && !left.is_empty() {
            place.clear();
            return Ok(Some(order.clone()));
        }
        place.set_times();
        let again = (!left.is_empty()).then(|| Unpack {
            files: left.iter().filter(|entry| !entry.is_dir).count() as u64,
            size: left.iter().map(|entry| entry.size).sum(),
            rest: Some(Rest {
                base: place.base.clone(),
                skip: place.skip,
                folders: place.folders.clone(),
                left: left.iter().map(|entry| entry.parts.clone()).collect(),
            }),
            ..order.clone()
        });
        places.push(place);
        Ok(again)
    }

    pub(super) fn run_pack(&self, job: &Arc<Job>, order: &Pack, actions: &mut Vec<Action>) -> Result<(), Flow> {
        let parcel = Parcel::gather(&order.items, &|| self.cancelled(job)).map_err(|_| Flow::Cancelled)?;
        job.view.lock().links = parcel.links;
        let sizes = parcel.items.iter().map(|item| item.size);
        let write = |to: &Path, progress: Progress| parcel.write(to, order.password.as_ref(), progress);
        self.write_one(job, &order.dest, &order.name, sizes, write, actions)
    }

    pub(super) fn run_bundle(
        &self,
        job: &Arc<Job>,
        project: &Path,
        dest: &Path,
        extras: BundleExtras,
        actions: &mut Vec<Action>,
    ) -> Result<(), Flow> {
        let contents = match project::gather(project, &|| self.cancelled(job)) {
            Ok(contents) => contents,
            Err(error) if error.code == ErrorCode::Cancelled => return Err(Flow::Cancelled),
            Err(error) => {
                self.fail(job, project, error);
                return Ok(());
            }
        };
        let write = |to: &Path, progress: Progress| contents.write(to, extras, progress);
        self.write_one(job, dest, &contents.file_name(), contents.sizes(extras), write, actions)
    }

    /// `dest`에 파일 하나를 만든다. `sizes`는 넣을 것 하나하나의 크기다. 읽지 못한 것이 있으면 만들지 않는다.
    pub(super) fn write_one(
        &self,
        job: &Arc<Job>,
        dest: &Path,
        name: &str,
        sizes: impl Iterator<Item = u64>,
        write: impl Fn(&Path, Progress) -> Result<Vec<(PathBuf, AppError)>>,
        actions: &mut Vec<Action>,
    ) -> Result<(), Flow> {
        // 항목마다, 그것을 넣기 시작할 때까지 끝난 몫
        let (mut starts, mut total) = (Vec::new(), 0);
        for size in sizes {
            starts.push(total);
            total += PER_FILE + size;
        }
        self.expect(job, starts.len() as u64, total);
        self.wait_turn(job)?;
        let made = self.persist(job, || {
            let mut failed = Vec::new();
            let made = transfer::create_file(dest, name, |to| {
                failed = write(to, &mut |index, read| {
                    job.view.lock().files_done = index as u64;
                    self.progress(job, starts[index] + read);
                    self.checkpoint(job).is_ok()
                })?;
                Ok(failed.is_empty())
            })?;
            Ok((made, failed))
        });
        match made {
            Ok((made, failed)) => {
                failed.into_iter().for_each(|(path, error)| self.fail(job, &path, error));
                actions.extend(made.map(Action::Created));
            }
            Err(Flow::Failed(error)) => self.fail(job, dest, error),
            Err(flow) => return Err(flow),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chosen_things_are_found_at_once() {
        let parts = |path: &str| path.split('/').map(String::from).collect::<Vec<_>>();
        let picks = Picks::new(&["일/사진", "글.txt", "일/사진/바다.jpg", "Docs"].map(parts));
        let of = |path: &str| picks.of(&parts(path));
        assert_eq!([of("일/사진"), of("일/사진/안/산.jpg"), of("일/사진/바다.jpg")], [Some(0); 3]);
        assert_eq!([of("글.txt"), of("DOCS/a.txt")], [Some(1), Some(3)]);
        assert_eq!([of("일"), of("일/사진 (2)/a.jpg"), of("일사진"), of("글.txt.bak")], [None; 4]);
        // 맨 위를 고른 것은 모두 고른 것이다.
        assert_eq!(Picks::new(&[Vec::new()]).of(&parts("일/사진")), Some(0));
        assert_eq!(Picks::default().of(&parts("일")), None);
    }
}

//! 사진 변환, PDF로 묶기, PDF 쪽 빼내기. 늘 새 파일을 만들고 원본은 읽기만 한다.

use super::{
    archive::new_folder,
    engine::{Engine, Flow, Job, Spec, PER_FILE},
    history::Action,
    transfer,
};
use crate::{
    archive::pack::Progress,
    convert::{at_once, pages, pdf, picture},
    error::{At, Result},
    paths, platform,
};
use std::{
    fs::File,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

/// 여러 장을 바꾸면 이 이름의 새 폴더에 모은다
const FOLDER: &str = "변환한 사진";

/// 형식이나 크기를 바꿀 사진들
#[derive(Clone)]
pub struct Convert {
    pub items: Vec<PathBuf>,
    /// 한 장이면 여기에, 여러 장이면 여기에 만든 새 폴더에 둔다
    pub dest: PathBuf,
    pub order: picture::Order,
    /// 일부만 바꾸고 다시 할 때 쓴다. 그때 만든 폴더에 이어서 넣는다
    folder: Option<PathBuf>,
}

impl Convert {
    pub fn new(items: Vec<PathBuf>, dest: PathBuf, order: picture::Order) -> Self {
        Self { items, dest, order, folder: None }
    }
}

/// 차례대로 이어 PDF 하나로 만들 사진과 PDF
#[derive(Clone)]
pub struct Merge {
    pub items: Vec<PathBuf>,
    /// 사진마다 오른쪽으로 몇 번 돌릴지. 적지 않은 것은 그대로다
    pub turns: Vec<u8>,
    /// 한 쪽에 놓을 사진의 수. 1, 2, 4 가운데 하나다
    pub per: usize,
    pub dest: PathBuf,
    pub name: String,
}

/// PDF에서 빼낼 쪽
#[derive(Clone)]
pub struct Extract {
    pub item: PathBuf,
    /// 1부터 센다
    pub pages: Vec<u32>,
    pub dest: PathBuf,
    pub name: String,
}

fn size(path: &PathBuf) -> u64 {
    path.metadata().map_or(0, |meta| meta.len())
}

impl Engine {
    pub fn convert(self: &Arc<Self>, window: &str, order: Convert) -> u64 {
        self.start(window, Spec::Convert(order))
    }

    pub fn merge(self: &Arc<Self>, window: &str, order: Merge) -> u64 {
        self.start(window, Spec::Merge(order))
    }

    pub fn extract(self: &Arc<Self>, window: &str, order: Extract) -> u64 {
        self.start(window, Spec::Extract(order))
    }

    pub(super) fn run_merge(&self, job: &Arc<Job>, order: &Merge, actions: &mut Vec<Action>) -> Result<(), Flow> {
        let write = |to: &Path, progress: Progress| pdf::merge(&order.items, &order.turns, order.per, to, progress);
        self.write_one(job, &order.dest, &order.name, order.items.iter().map(size), write, actions)
    }

    pub(super) fn run_extract(&self, job: &Arc<Job>, order: &Extract, actions: &mut Vec<Action>) -> Result<(), Flow> {
        let write = |to: &Path, progress: Progress| pages::extract(&order.item, &order.pages, to, progress);
        self.write_one(job, &order.dest, &order.name, [size(&order.item)].into_iter(), write, actions)
    }

    pub(super) fn run_convert(&self, job: &Arc<Job>, order: &Convert, actions: &mut Vec<Action>) -> Result<(), Flow> {
        let sizes: Vec<u64> = order.items.iter().map(size).collect();
        let total = sizes.iter().fold(0, |sum: u64, size| sum.saturating_add(PER_FILE).saturating_add(*size));
        self.expect(job, sizes.len() as u64, total);
        self.wait_turn(job)?;
        let kept = order.folder.clone().filter(|folder| folder.is_dir());
        let mut fresh = None;
        if kept.is_none() && order.items.len() > 1 {
            match self.persist(job, || new_folder(&order.dest, FOLDER)) {
                Ok(folder) => fresh = Some(folder),
                Err(Flow::Failed(error)) => {
                    self.fail(job, &order.dest, error);
                    *job.again.lock() = Some(Spec::Convert(order.clone()));
                    return Ok(());
                }
                Err(flow) => return Err(flow),
            }
        }
        let folder = kept.as_ref().or(fresh.as_ref()).unwrap_or(&order.dest);
        let (mut made, mut left) = (Vec::new(), Vec::new());
        let done = self.convert_all(job, order, folder, &sizes, &mut made, &mut left);
        if done.is_err() {
            for path in &made {
                let _ = platform::remove_file(path);
            }
            made.clear();
        }
        // 하나도 만들지 못했으면 빈 폴더를 남기지 않는다.
        if let Some(folder) = fresh.as_ref().filter(|_| made.is_empty()) {
            let _ = platform::remove_dir(folder);
        }
        done?;
        if !left.is_empty() {
            let folder = if made.is_empty() { kept.clone() } else { kept.clone().or(fresh.clone()) };
            *job.again.lock() = Some(Spec::Convert(Convert { items: left, folder, ..order.clone() }));
        }
        match fresh {
            Some(folder) if !made.is_empty() => actions.push(Action::Created(folder)),
            _ => actions.extend(made.into_iter().map(Action::Created)),
        }
        Ok(())
    }

    /// 사진을 푸는 데 오래 걸려서 몇 장씩 함께 하고, 적는 것은 차례대로 한다.
    fn convert_all(
        &self,
        job: &Job,
        order: &Convert,
        folder: &Path,
        sizes: &[u64],
        made: &mut Vec<PathBuf>,
        left: &mut Vec<PathBuf>,
    ) -> Result<(), Flow> {
        let mut finished = 0;
        let mut at = 0;
        while at < order.items.len() {
            self.checkpoint(job)?;
            let count = at_once(sizes[at..].iter().copied());
            let (items, sizes) = (&order.items[at..at + count], &sizes[at..at + count]);
            at += count;
            let ready: Vec<Option<Vec<u8>>> = thread::scope(|scope| {
                let running: Vec<_> =
                    items.iter().map(|path| scope.spawn(|| picture::convert(path, order.order).ok())).collect();
                running.into_iter().map(|one| one.join().ok().flatten()).collect()
            });
            for ((path, size), mut ready) in items.iter().zip(sizes).zip(ready) {
                let written = self.persist(job, || {
                    // 앞에서 되지 않은 것은 디스크가 빠진 탓일 수도 있어, 여기서 다시 하며 까닭을 본다.
                    let bytes = ready.take().map_or_else(|| picture::convert(path, order.order), Ok).at(path)?;
                    write(path, &bytes, folder, picture::extension(order.order.format))
                });
                match written {
                    Ok(path) => {
                        made.extend(path);
                        job.view.lock().files_done += 1;
                    }
                    Err(Flow::Failed(error)) => {
                        self.fail(job, path, error);
                        left.push(path.clone());
                    }
                    Err(flow) => return Err(flow),
                }
                finished += PER_FILE + size;
                self.progress(job, finished);
            }
        }
        Ok(())
    }
}

/// 원본과 같은 이름과 날짜로 적는다. 날짜로 늘어놓았을 때 찍은 차례가 그대로다.
fn write(from: &Path, bytes: &[u8], folder: &Path, ext: &str) -> Result<Option<PathBuf>> {
    let name = paths::file_name(from);
    let name = format!("{}{ext}", paths::split_name(&name, false).0);
    let modified = from.metadata().and_then(|meta| meta.modified()).ok();
    transfer::create_file(folder, &name, |to| {
        let mut file = File::create_new(to).at(to)?;
        file.write_all(bytes).at(to)?;
        file.sync_all().at(to)?;
        drop(file);
        if let Some(modified) = modified {
            let _ = platform::set_modified(to, modified);
        }
        Ok(true)
    })
}

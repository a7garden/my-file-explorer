//! 옮기기 전에 할 일을 모두 적어 둔다. 같은 이름은 이때 찾아서 한 번에 묻는다.

use super::{
    engine::Volumes,
    look::{near_name, About, Eyes, What},
};
use crate::{
    error::{AppError, ErrorCode, Result},
    model::{Conflict, ConflictChoice, Decision},
    paths,
};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "core.ts", rename = "TransferMode")]
pub enum Mode {
    Copy,
    Move,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// 이 폴더 안에 같은 이름으로
    Into(PathBuf),
    /// 정확히 이 경로로
    Exactly(PathBuf),
    /// 정확히 이 경로로. 거기에 있는 것을 바꾸기로 이미 정했다
    Over(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub from: PathBuf,
    pub to: Target,
    /// 복사는 끝났고 원본만 지우지 못한 것
    pub finish: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    /// 같은 디스크 안에서 통째로 자리만 바꾼다
    Rename,
    Dir,
    File,
    Link,
    /// 복사본이 온전한지 다시 보고 원본을 지운다
    Finish,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub from: PathBuf,
    pub to: PathBuf,
    pub kind: NodeKind,
    pub size: u64,
    pub replace: bool,
    conflict: Option<u32>,
}

/// 사용자가 고른 항목 하나와 그 안의 모든 것. 폴더가 안의 파일보다 먼저 온다.
#[derive(Debug, Clone)]
pub struct Item {
    pub from: PathBuf,
    pub to: PathBuf,
    /// 다른 디스크로 옮기므로 복사한 뒤 원본을 지워야 한다
    pub across: bool,
    /// 어느 한쪽이라도 서버에 있다
    pub far: bool,
    /// 이미 있으면 묻지 않고 바꾼다
    pub over: bool,
    pub nodes: Vec<Node>,
}

impl Item {
    /// 하지 못한 것을 다시 할 때의 자리. 한번 바꾸기로 한 것은 또 묻지 않는다.
    pub fn again(&self, node: &Node) -> Target {
        let to = node.to.clone();
        if self.over || node.replace {
            Target::Over(to)
        } else {
            Target::Exactly(to)
        }
    }
}

#[derive(Default)]
pub struct Plan {
    pub items: Vec<Item>,
    pub conflicts: Vec<Conflict>,
    pub failures: Vec<(Pair, AppError)>,
    /// 폴더를 가리키는 링크라서 두고 온 것
    pub links: u32,
}

pub struct Planner<'a> {
    mode: Mode,
    volumes: &'a dyn Volumes,
    cancelled: &'a dyn Fn() -> bool,
    eyes: &'a Eyes<'a>,
    plan: Plan,
    /// 이번 작업에서 이미 쓰기로 한 자리
    taken: HashSet<String>,
}

impl Pair {
    pub fn target(&self) -> PathBuf {
        match &self.to {
            // 서버에는 Windows에서 쓸 수 없는 이름도 있다.
            Target::Into(dir) if paths::is_remote(&self.from) && !paths::is_remote(dir) => {
                dir.join(near_name(&paths::file_name(&self.from)))
            }
            Target::Into(dir) => paths::child(dir, self.from.file_name().unwrap_or_default()),
            Target::Exactly(to) | Target::Over(to) => to.clone(),
        }
    }

    /// 담길 폴더
    pub fn dir(&self) -> &Path {
        match &self.to {
            Target::Into(dir) => dir,
            Target::Exactly(to) | Target::Over(to) => to.parent().unwrap_or(to),
        }
    }

    pub fn is_far(&self) -> bool {
        paths::is_remote(&self.from) || paths::is_remote(self.dir())
    }
}

impl<'a> Planner<'a> {
    pub fn new(mode: Mode, volumes: &'a dyn Volumes, cancelled: &'a dyn Fn() -> bool, eyes: &'a Eyes<'a>) -> Self {
        Self { mode, volumes, cancelled, eyes, plan: Plan::default(), taken: HashSet::new() }
    }

    pub fn build(mut self, pairs: &[Pair]) -> Result<Plan> {
        // 서버에 있는 것을 여럿 골랐으면 하나씩 묻지 않고 폴더를 한 번에 읽는다.
        if let Some(pair) = pairs.iter().filter(|pair| paths::is_remote(&pair.from)).nth(2) {
            let _ = self.eyes.there(&pair.from);
        }
        for pair in pairs {
            match self.item(pair) {
                Ok(Some(item)) => self.plan.items.push(item),
                Ok(None) => {}
                Err(e) if e.code == ErrorCode::Cancelled => return Err(e),
                Err(e) => self.plan.failures.push((pair.clone(), e)),
            }
        }
        Ok(self.plan)
    }

    fn item(&mut self, pair: &Pair) -> Result<Option<Item>> {
        let from = &pair.from;
        if paths::is_remote(from) && paths::is_root(from) {
            return Err(AppError::unsupported("서버 전체는 옮기거나 복사할 수 없습니다").at(from));
        }
        let mut about = self.eyes.about(from)?;
        if paths::is_root(from) {
            return Err(AppError::unsupported("디스크 전체는 옮기거나 복사할 수 없습니다").at(from));
        }
        let far = pair.is_far();
        let mut to = pair.target();
        let dir = to.parent().unwrap_or(&to).to_path_buf();
        if about.looks_dir() && paths::is_inside(&dir, from) {
            return Err(AppError::new(ErrorCode::IntoItself, "폴더를 그 폴더 안에 넣을 수 없습니다").at(from));
        }
        if pair.finish {
            let mut nodes = Vec::new();
            self.finish(from, &to, &about, &mut nodes)?;
            return Ok(Some(Item { from: from.clone(), to, across: true, far, over: false, nodes }));
        }
        let across = self.mode == Mode::Move && self.volumes.of(from) != self.volumes.of(&dir);
        if far && (across || self.mode == Mode::Copy) {
            about = self.eyes.follow(from, about);
            if about.what == What::DirLink {
                if across {
                    let why = "다른 폴더로 이어진 링크는 서버로 옮기거나 서버에서 가져올 수 없습니다";
                    return Err(AppError::unsupported(why).at(from));
                }
                // 링크를 골라 복사하면 그것이 가리키는 폴더를 복사한다.
                about.what = What::Dir;
            }
        }
        let is_dir = about.looks_dir();
        let name = paths::file_name(&to);
        if paths::same(from, &to) {
            if self.mode == Mode::Move {
                return Ok(None);
            }
            // 같은 폴더에 붙여넣으면 복사본을 만든다.
            self.eyes.there(&to)?;
            to = paths::copy_name(&dir, &name, is_dir, &|p| self.is_taken(p));
        } else if self.taken.contains(&paths::key(&to)) {
            // 이름이 같은 항목을 서로 다른 폴더에서 함께 골랐다. 둘 다 남긴다.
            to = paths::free_name(&dir, &name, is_dir, &|p| self.is_taken(p));
        }
        self.taken.insert(paths::key(&to));

        let (asked, mut nodes) = (self.plan.conflicts.len(), Vec::new());
        if self.mode == Mode::Move && !across {
            self.rename(from, &to, &about, &mut nodes)?;
        } else {
            self.transfer(from, &to, &about, far, &mut nodes)?;
        }
        let over = matches!(pair.to, Target::Over(_));
        if over {
            // 바꾸기로 하고 시킨 일이라 다시 묻지 않는다.
            for node in &mut nodes {
                node.replace = node.conflict.take().is_some_and(|id| self.plan.conflicts[id as usize].can_replace);
            }
            self.plan.conflicts.truncate(asked);
        }
        Ok(Some(Item { from: from.clone(), to, across, far, over, nodes }))
    }

    fn is_taken(&self, path: &Path) -> bool {
        self.taken.contains(&paths::key(path)) || self.eyes.is_there(path)
    }

    /// 같은 디스크 안의 이동. 이름이 겹치는 폴더만 안으로 들어가 하나씩 옮긴다.
    fn rename(&mut self, from: &Path, to: &Path, about: &About, nodes: &mut Vec<Node>) -> Result<()> {
        self.check()?;
        let there = self.eyes.there(to)?;
        let merge = about.is_dir() && there.as_ref().is_some_and(About::is_dir);
        if !merge {
            let conflict = there.map(|there| self.conflict(from, about, to, &there));
            nodes.push(Node {
                from: from.into(),
                to: to.into(),
                kind: NodeKind::Rename,
                size: 0,
                replace: false,
                conflict,
            });
            return Ok(());
        }
        nodes.push(Node {
            from: from.into(),
            to: to.into(),
            kind: NodeKind::Dir,
            size: 0,
            replace: false,
            conflict: None,
        });
        for (path, to, about) in self.eyes.inside(from, to)? {
            self.rename(&path, &to, &about, nodes)?;
        }
        Ok(())
    }

    fn transfer(&mut self, from: &Path, to: &Path, about: &About, far: bool, nodes: &mut Vec<Node>) -> Result<()> {
        self.check()?;
        let there = self.eyes.there(to)?;
        let kind = match about.what {
            What::Dir => NodeKind::Dir,
            What::File => NodeKind::File,
            // 서버와는 링크를 주고받을 수 없어 가리키는 파일의 내용을 옮긴다.
            What::Link if far => NodeKind::File,
            What::Link | What::DirLink => NodeKind::Link,
        };
        let merge = kind == NodeKind::Dir && there.as_ref().is_some_and(About::is_dir);
        let conflict = there.filter(|_| !merge).map(|there| self.conflict(from, about, to, &there));
        let size = if kind == NodeKind::File { about.size } else { 0 };
        nodes.push(Node { from: from.into(), to: to.into(), kind, size, replace: false, conflict });
        if kind == NodeKind::Dir {
            // 폴더를 자기 자신 옆에 복사할 때 방금 만든 것을 다시 읽지 않도록 목록을 먼저 읽는다.
            for (path, to, mut about) in self.eyes.inside(from, to)? {
                if far {
                    about = self.eyes.follow(&path, about);
                }
                // 링크를 따라가면 엉뚱한 폴더를 통째로 옮기거나 끝없이 돌 수 있다.
                if about.what == What::DirLink {
                    self.plan.links += 1;
                    continue;
                }
                self.transfer(&path, &to, &about, far, nodes)?;
            }
        }
        Ok(())
    }

    /// 이미 복사해 둔 것을 확인하고 원본을 지우는 일
    fn finish(&self, from: &Path, to: &Path, about: &About, nodes: &mut Vec<Node>) -> Result<()> {
        let (kind, size) = if about.is_dir() { (NodeKind::Dir, 0) } else { (NodeKind::Finish, about.size) };
        nodes.push(Node { from: from.into(), to: to.into(), kind, size, replace: false, conflict: None });
        if about.is_dir() {
            for (path, to, about) in self.eyes.inside(from, to)? {
                self.finish(&path, &to, &about, nodes)?;
            }
        }
        Ok(())
    }

    fn conflict(&mut self, from: &Path, about: &About, to: &Path, there: &About) -> u32 {
        let id = self.plan.conflicts.len() as u32;
        self.plan.conflicts.push(Conflict {
            id,
            source: about.brief(from),
            target: there.brief(to),
            can_replace: !about.looks_dir() && !there.looks_dir(),
        });
        id
    }

    fn check(&self) -> Result<()> {
        if (self.cancelled)() {
            Err(AppError::cancelled())
        } else {
            Ok(())
        }
    }
}

impl Plan {
    /// 사용자의 답을 반영한다. 답이 없는 것은 건너뛴다. 조용히 덮어쓰는 길은 없다.
    pub fn decide(&mut self, decisions: &[Decision], eyes: &Eyes) {
        let choices: HashMap<u32, ConflictChoice> = decisions.iter().map(|d| (d.id, d.choice)).collect();
        let mut taken: HashSet<String> = self.items.iter().flat_map(|i| &i.nodes).map(|n| paths::key(&n.to)).collect();
        for item in &mut self.items {
            let mut kept: Vec<Node> = Vec::with_capacity(item.nodes.len());
            let mut skipped: Vec<PathBuf> = Vec::new();
            // 새 이름을 얻은 폴더. 옮기기 전의 자리, 가려던 자리, 갈 자리
            let mut moved: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
            for mut node in std::mem::take(&mut item.nodes) {
                if skipped.iter().any(|dir| node.from.starts_with(dir)) {
                    continue;
                }
                // 이름을 바꾼 폴더 안의 항목은 새 이름을 따라간다. 서버에 있던 이름은 이미 고쳐 두었으므로 가려던 자리에서 옮긴다.
                let planned = node.to.clone();
                if let Some((_, old, new)) = moved.iter().rev().find(|(from, ..)| node.from.starts_with(from)) {
                    node.to = paths::rebase(&planned, old, new).unwrap_or(planned.clone());
                }
                if let Some(id) = node.conflict.take() {
                    let Conflict { can_replace, source, .. } = &self.conflicts[id as usize];
                    match choices.get(&id).copied().unwrap_or(ConflictChoice::Skip) {
                        ConflictChoice::Replace if *can_replace => node.replace = true,
                        ConflictChoice::KeepBoth => {
                            let dir = node.to.parent().unwrap_or(&node.to).to_path_buf();
                            let name = paths::file_name(&node.to);
                            let is_taken = |p: &Path| taken.contains(&paths::key(p)) || eyes.is_there(p);
                            node.to = paths::free_name(&dir, &name, source.is_dir, &is_taken);
                            taken.insert(paths::key(&node.to));
                            if node.kind == NodeKind::Dir {
                                moved.push((node.from.clone(), planned, node.to.clone()));
                            }
                        }
                        _ => {
                            if node.kind == NodeKind::Dir {
                                skipped.push(node.from.clone());
                            }
                            continue;
                        }
                    }
                }
                kept.push(node);
            }
            if let Some(first) = kept.first().filter(|n| n.from == item.from) {
                item.to = first.to.clone();
            }
            item.nodes = kept;
        }
        self.items.retain(|item| !item.nodes.is_empty());
        self.conflicts.clear();
    }

    /// 내용을 실제로 옮겨 적는 일이 있는지. 자리만 바꾸는 일은 바로 끝난다.
    pub fn writes_data(&self) -> bool {
        self.items.iter().flat_map(|i| &i.nodes).any(|n| matches!(n.kind, NodeKind::File | NodeKind::Finish))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::SystemVolumes;

    /// 폴더를 따로 두기로 하면 안의 것도 새 폴더로 간다. 그때도 이 컴퓨터에서 쓸 수 있게 고친 이름이어야 한다.
    #[test]
    fn what_is_inside_a_kept_folder_keeps_the_name_it_was_given() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("일"), "폴더가 아닌 것").unwrap();
        let far = Path::new("sftp://nas/일");
        let node =
            |from: PathBuf, to: PathBuf, kind, conflict| Node { from, to, kind, size: 0, replace: false, conflict };
        let to = tmp.path().join("일");
        let about = About { what: What::Dir, size: 0, modified: 0 };
        let conflict = Conflict { id: 0, source: about.brief(far), target: about.brief(&to), can_replace: false };
        let nodes = vec![
            node(far.into(), to.clone(), NodeKind::Dir, Some(0)),
            node(paths::child(far, "안"), to.join("안"), NodeKind::Dir, None),
            node(
                paths::child(&far.join("안"), "회의 12:30.txt"),
                to.join("안").join("회의 12_30.txt"),
                NodeKind::File,
                None,
            ),
        ];
        let item = Item { from: far.into(), to, across: false, far: true, over: false, nodes };
        let mut plan = Plan { items: vec![item], conflicts: vec![conflict], ..Plan::default() };
        let quit = || false;
        plan.decide(&[Decision { id: 0, choice: ConflictChoice::KeepBoth }], &Eyes::new(&SystemVolumes, &quit));
        let to: Vec<_> = plan.items[0].nodes.iter().map(|node| node.to.clone()).collect();
        let new = tmp.path().join("일 (2)");
        assert_eq!(to, [new.clone(), new.join("안"), new.join("안").join("회의 12_30.txt")]);
    }
}

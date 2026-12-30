//! 디스크 정리. 앱이 찾아 보여 준 것 가운데 고른 것만 지운다.
//!
//! 프로그램이 다시 만드는 것은 바로 지우고, 내 파일은 휴지통으로 옮긴다. 누가 쓰고 있는 것은 건드리지 않고 센다.

use super::{
    engine::{Engine, Flow, Job, Spec, PER_FILE},
    history::Action,
    partial_path, transfer,
};
use crate::{
    clean::{is_unpacked, measure, settle_dates, Mine, Piece, Scan, What},
    error::{AppError, ErrorCode, Result},
    model::{CleanKind, Cleaned, JobPhase},
    platform,
};
use std::{
    collections::{BTreeSet, HashSet},
    path::Path,
    sync::Arc,
};

/// 화면에서 고른 것
#[derive(Debug, Clone)]
pub struct Picks {
    /// 찾은 것의 번호
    pub ids: Vec<u32>,
    /// 화면이 어디까지 보여 주었는지
    pub seen: u32,
}

impl Engine {
    /// 찾아 둔 것 가운데 고른 것을 지운다.
    pub fn clean(self: &Arc<Self>, window: &str, scan: Arc<Scan>, picks: Picks) -> u64 {
        self.start(window, Spec::Clean(scan, picks))
    }

    pub(super) fn run_clean(
        &self,
        job: &Job,
        scan: &Scan,
        picks: &Picks,
        actions: &mut Vec<Action>,
    ) -> Result<(), Flow> {
        let mut cleaned = Cleaned::default();
        let result = self.clean_up(job, scan, picks, &mut cleaned, actions);
        scan.settle(&picks.ids);
        job.view.lock().cleaned = Some(cleaned);
        result
    }

    fn clean_up(
        &self,
        job: &Job,
        scan: &Scan,
        picks: &Picks,
        cleaned: &mut Cleaned,
        actions: &mut Vec<Action>,
    ) -> Result<(), Flow> {
        let (mut pieces, mut binned, mut mine) = (Vec::new(), HashSet::new(), Vec::new());
        for what in scan.take(&picks.ids, picks.seen) {
            self.checkpoint(job)?;
            match what {
                // 찾은 뒤에 그 프로그램을 켰을 수도 있다.
                What::Junk(spot) => {
                    let found = spot.pieces(&|| self.checkpoint(job).is_err());
                    if spot.is_used() {
                        cleaned.left += found.iter().map(|piece| piece.measure.files as u32).sum::<u32>();
                    } else {
                        pieces.extend(found);
                    }
                }
                What::Binned(list) => binned.extend(list.iter().map(|(id, _)| id.clone())),
                What::Mine(one) => mine.push(one),
            }
        }
        let small = pieces.iter().map(|piece| piece.measure.files).sum::<u64>() + (binned.len() + mine.len()) as u64;
        let compared: u64 = mine.iter().filter(|one| one.keep.is_some()).map(|one| one.bytes).sum();
        self.expect(job, small, small * PER_FILE + compared);
        self.phase(job, JobPhase::Running);

        let mut emptied = BTreeSet::new();
        for piece in &pieces {
            self.checkpoint(job)?;
            emptied.extend(piece.path.parent());
            let left = self.wipe(job, piece);
            cleaned.freed += piece.measure.bytes.saturating_sub(left.bytes);
            cleaned.left += left.files as u32;
        }
        self.tell_changed(emptied);
        self.empty_bin(job, scan.root(), &binned, cleaned)?;
        for one in &mine {
            let weight = PER_FILE + if one.keep.is_some() { one.bytes } else { 0 };
            let before = job.meter.lock().done;
            let mut tick = |done: u64| {
                self.progress(job, before + done);
                self.checkpoint(job).is_ok()
            };
            let op = || {
                let _released = self.release(&one.path);
                check(one, &mut tick)?;
                Ok(vec![transfer::trash(&one.path)?])
            };
            if self.attempt(job, &one.path, weight, op, actions)? {
                cleaned.moved += 1;
                cleaned.moved_bytes += one.bytes;
            }
        }
        Ok(())
    }

    /// 한 덩어리를 지우고, 지우지 못하고 남은 것을 잰다.
    ///
    /// 폴더는 이름부터 바꿔 본다. 안의 파일을 하나라도 누가 열어 두었으면 Windows가 바꿔 주지 않으므로,
    /// 켜져 있는 프로그램의 것을 반쯤 지우는 일이 없다.
    fn wipe(&self, job: &Job, piece: &Piece) -> crate::clean::Measure {
        let path = piece.path.as_path();
        let _released = self.release(path);
        let is_dir = path.symlink_metadata().is_ok_and(|meta| meta.is_dir());
        let away = if is_dir { partial_path(path.parent().unwrap_or(path)) } else { path.to_path_buf() };
        let before = job.meter.lock().done;
        let mut done = 0;
        if !is_dir || platform::rename(path, &away).is_ok() {
            let _ = transfer::delete(&away, &mut || {
                done += 1;
                job.view.lock().files_done += 1;
                self.progress(job, before + done * PER_FILE);
                self.checkpoint(job).is_ok()
            });
            if is_dir && away.symlink_metadata().is_ok() {
                settle_dates(&away, piece.measure.newest);
                let _ = platform::rename(&away, path);
            }
        }
        self.progress(job, before + piece.measure.files * PER_FILE);
        measure(path, &|| false)
    }

    /// 한꺼번에 비우면 얼마나 했는지 알 수 없고 멈출 수도 없어서, 조금씩 나눠 비운다.
    fn empty_bin(&self, job: &Job, root: &Path, ids: &HashSet<String>, cleaned: &mut Cleaned) -> Result<(), Flow> {
        const AT_ONCE: usize = 100;
        if ids.is_empty() {
            return Ok(());
        }
        let mut items = platform::trash_on(root);
        items.retain(|item| ids.contains(&*item.id.to_string_lossy()));
        while !items.is_empty() {
            self.checkpoint(job)?;
            let some = items.split_off(items.len().saturating_sub(AT_ONCE));
            let size = |item: &trash::TrashItem| measure(&platform::trash_place(item), &|| false).bytes;
            let (count, bytes) = (some.len() as u64, some.iter().map(size).sum::<u64>());
            if let Err(error) = platform::purge(some) {
                self.fail(job, root, error);
            } else {
                cleaned.freed += bytes;
                job.view.lock().files_done += count;
            }
            let before = job.meter.lock().done;
            self.progress(job, before + count * PER_FILE);
        }
        Ok(())
    }
}

/// 찾았을 때와 같은지, 버려도 된다고 한 까닭이 아직 맞는지 지우기 바로 전에 다시 본다.
fn check(one: &Mine, tick: transfer::Progress) -> Result<()> {
    let changed = |text: &str| AppError::new(ErrorCode::VerifyFailed, text).at(&one.path);
    if !one.is_there() {
        return Err(changed("찾은 뒤에 바뀌어서 그대로 두었습니다"));
    }
    if one.kind == CleanKind::Archive && !is_unpacked(&one.path) {
        return Err(changed("풀어 둔 것이 달라져서 그대로 두었습니다"));
    }
    if one.is_awake() {
        return Err(changed("다시 쓰는 프로젝트의 것이라 그대로 두었습니다"));
    }
    let Some(keep) = &one.keep else { return Ok(()) };
    let number = platform::file_number(&one.path);
    if number.is_some() && number == platform::file_number(keep) {
        return Err(changed("남겨 둘 것과 같은 파일이라 그대로 두었습니다"));
    }
    transfer::verify(keep, &one.path, tick)
}

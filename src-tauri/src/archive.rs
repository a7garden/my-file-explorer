//! 압축 풀기와 압축하기 명령

use crate::commands::{change_in, reach, reach_all, Shared};
use explorer_core::{
    archive::{
        names::set_of,
        pack::{file_name, plan},
    },
    error::{AppError, ErrorCode, Result},
    listing::to_path,
    model::PackPlan,
    ops::{inside::check_writable, Care, Pack, Unpack},
    paths,
    secret::Secret,
    store::now_ms,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use tauri::{Runtime, WebviewWindow};

/// 압축 파일을 저마다 제 옆에 풀기. `dest`를 골랐으면 모두 그 폴더에 풀기
/// 비밀번호를 모르면 아무것도 풀지 않고 어느 것인지 알림. `unlock`으로 알려 주고 다시 부름
#[tauri::command]
pub fn unpack<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    paths: Vec<String>,
    dest: Option<String>,
) -> Result<()> {
    let secrets = app.archives.secrets();
    // 나눈 것은 어느 것으로 풀어도 다 풀림. 모두 골랐어도 한 번만 풀기
    let mut sets = HashSet::new();
    let list = paths.iter().filter(|path| sets.insert(set_of(&paths::key(Path::new(path))))).map(|path| {
        let zip = reach(&app, path)?;
        let dest = match &dest {
            Some(dest) => change_in(&app, dest)?,
            None => change_in(&app, &paths::display(zip.parent().unwrap_or(&zip)))?,
        };
        // 압축 파일 안에 든 압축 파일이면 꺼내서 풀기
        let file = app.archives.real(&zip, Care::Asked, &|| false)?;
        Unpack::new(file, dest, &secrets).map_err(|error| error.at(&zip))
    });
    let list = list.collect::<Result<_>>()?;
    if let Some(dest) = dest {
        // 다음에 ‘다른 폴더로’에서 먼저 보여 줌
        app.store.add_move_target(&to_path(&dest)?, now_ms())?;
    }
    app.engine.unpack(window.label(), list);
    Ok(())
}

/// 압축 파일의 비밀번호를 알려 줌. 맞으면 앱을 닫을 때까지 기억하고 `true`를 돌려줌
#[tauri::command]
pub fn unlock(app: Shared, path: String, password: Secret) -> Result<bool> {
    app.archives.unlock(&reach(&app, &path)?, password)
}

/// 압축하기 창에 미리 적을 이름과 자리
#[tauri::command]
pub fn plan_pack(app: Shared, paths: Vec<String>, dest: Option<String>) -> Result<PackPlan> {
    plan_new(&app, &paths, dest, "zip")
}

#[tauri::command]
pub fn pack<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    paths: Vec<String>,
    dest: String,
    name: String,
    password: Option<Secret>,
) -> Result<()> {
    let items = reach_all(&app, &paths)?;
    let (dest, name) = new_file(&app, &items, &dest, &name, "zip", false)?;
    app.engine.pack(window.label(), Pack { items, dest, name, password });
    Ok(())
}

/// 새로 만들 파일의 이름과 자리를 미리 지음. 자리를 바꾸면 그 폴더에서 쓸 수 있는 이름을 다시 줌
pub fn plan_new(app: &Shared, paths: &[String], dest: Option<String>, ext: &str) -> Result<PackPlan> {
    let items = reach_all(app, paths)?;
    let dest = dest.map(|dest| reach(app, &dest)).transpose()?;
    Ok(plan(&items, ext, dest, &|dir| change_in(app, &paths::display(dir)).is_ok()))
}

/// 창에 적은 자리와 이름으로 `items`에서 새 파일을 만들 수 있는지 봄. `auto`면 이미 있는 이름에 번호를 붙임
pub fn new_file(
    app: &Shared,
    items: &[PathBuf],
    dest: &str,
    name: &str,
    ext: &str,
    auto: bool,
) -> Result<(PathBuf, String)> {
    let (name, dest) = (file_name(name, ext)?, change_in(app, dest)?);
    items.iter().try_for_each(|item| check_writable(item))?;
    if auto {
        let free = paths::file_name(&paths::free_name(&dest, &name, false, &|_| false));
        return Ok((dest, free));
    }
    let to = dest.join(&name);
    if paths::exists(&to) {
        return Err(AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다").at(&to));
    }
    Ok((dest, name))
}

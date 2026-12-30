//! 사진 변환, PDF로 묶기, PDF 쪽 빼내기 명령.

use crate::commands::{change_in, reach, reach_all, Shared};
use explorer_core::{
    archive::pack::{file_name, plan},
    convert::picture::Order,
    error::{AppError, ErrorCode, Result},
    model::{PackPlan, PictureFormat},
    ops::{inside::check_writable, Convert, Extract, Merge},
    paths,
};
use std::path::PathBuf;
use tauri::{Runtime, WebviewWindow};

/// 사진의 형식과 크기를 바꿔 새 파일로 만든다. `dest`를 고르지 않았으면 원본의 옆이다.
#[tauri::command]
pub fn convert_pictures<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    paths: Vec<String>,
    format: PictureFormat,
    longest: Option<u32>,
    dest: Option<String>,
) -> Result<()> {
    let items = reach_all(&app, &paths)?;
    let Some(first) = items.first() else { return Ok(()) };
    items.iter().try_for_each(|item| check_writable(item))?;
    let beside = || paths::display(first.parent().unwrap_or(first));
    let dest = change_in(&app, &dest.unwrap_or_else(beside))?;
    app.engine.convert(window.label(), Convert::new(items, dest, Order { format, longest }));
    Ok(())
}

/// PDF를 만드는 창에 미리 적어 둘 이름과 자리. 자리를 바꾸면 그 폴더에서 쓸 수 있는 이름을 다시 준다.
#[tauri::command]
pub fn plan_merge(app: Shared, paths: Vec<String>, dest: Option<String>) -> Result<PackPlan> {
    let items = reach_all(&app, &paths)?;
    let dest = dest.map(|dest| reach(&app, &dest)).transpose()?;
    Ok(plan(&items, "pdf", dest, &|dir| change_in(&app, &paths::display(dir)).is_ok()))
}

/// 사진과 PDF를 `paths`의 차례대로 이어 PDF 하나로 만든다. 사진은 `turns`만큼 오른쪽으로 돌려 한 쪽에 `per`장씩 놓는다.
#[tauri::command]
pub fn merge_pdfs<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    paths: Vec<String>,
    turns: Vec<u8>,
    per: usize,
    dest: String,
    name: String,
) -> Result<()> {
    let items = reach_all(&app, &paths)?;
    let (dest, name) = new_pdf(&app, &items, &dest, &name, false)?;
    app.engine.merge(window.label(), Merge { items, turns, per, dest, name });
    Ok(())
}

/// PDF에서 `pages`에 적은 쪽만 새 PDF로 만든다. 쪽은 1부터 센다.
/// `auto`는 사람이 적지 않고 고른 쪽을 보고 지은 이름이라는 뜻이다. 그런 이름이 이미 있으면 번호를 붙인다.
#[tauri::command]
pub fn extract_pages<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    path: String,
    pages: Vec<u32>,
    dest: String,
    name: String,
    auto: bool,
) -> Result<()> {
    let item = reach(&app, &path)?;
    let (dest, name) = new_pdf(&app, std::slice::from_ref(&item), &dest, &name, auto)?;
    app.engine.extract(window.label(), Extract { item, pages, dest, name });
    Ok(())
}

/// 창에 적은 자리와 이름으로 만들 수 있는지 본다.
fn new_pdf(app: &Shared, items: &[PathBuf], dest: &str, name: &str, auto: bool) -> Result<(PathBuf, String)> {
    let (name, dest) = (file_name(name, "pdf")?, change_in(app, dest)?);
    items.iter().try_for_each(|item| check_writable(item))?;
    let to = dest.join(&name);
    if auto {
        let free = paths::file_name(&paths::free_name(&dest, &name, false, &|_| false));
        return Ok((dest, free));
    }
    if paths::exists(&to) {
        return Err(AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다").at(&to));
    }
    Ok((dest, name))
}

//! 사진 변환, PDF로 묶기, PDF 쪽 빼내기 명령

use crate::{
    archive::{new_file, plan_new},
    commands::{change_in, reach, reach_all, Shared},
};
use explorer_core::{
    convert::picture::Order,
    error::Result,
    model::{PackPlan, PictureFormat},
    ops::{inside::check_writable, Convert, Extract, Merge},
    paths,
};
use tauri::{Runtime, WebviewWindow};

/// 사진의 형식과 크기를 바꿔 새 파일로 만듦. `dest`를 고르지 않았으면 원본의 옆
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

/// PDF를 만드는 창에 미리 적을 이름과 자리
#[tauri::command]
pub fn plan_merge(app: Shared, paths: Vec<String>, dest: Option<String>) -> Result<PackPlan> {
    plan_new(&app, &paths, dest, "pdf")
}

/// 사진과 PDF를 `paths`의 차례대로 이어 PDF 하나로 만듦
/// 사진은 `turns`만큼 오른쪽으로 돌려 한 쪽에 `per`장씩 놓음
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
    let (dest, name) = new_file(&app, &items, &dest, &name, "pdf", false)?;
    app.engine.merge(window.label(), Merge { items, turns, per, dest, name });
    Ok(())
}

/// PDF에서 `pages`에 적은 쪽만 새 PDF로 만듦. 쪽은 1부터 셈
/// `auto`는 고른 쪽을 보고 지은 이름이라는 뜻. 이미 있으면 번호를 붙임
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
    let (dest, name) = new_file(&app, std::slice::from_ref(&item), &dest, &name, "pdf", auto)?;
    app.engine.extract(window.label(), Extract { item, pages, dest, name });
    Ok(())
}

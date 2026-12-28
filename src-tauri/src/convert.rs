//! 사진 변환과 PDF 합치기 명령.

use crate::commands::{change_in, reach, reach_all, Shared};
use explorer_core::{
    archive::pack::{file_name, plan},
    convert::picture::Order,
    error::{AppError, ErrorCode, Result},
    model::{PackPlan, PictureFormat},
    ops::{inside::check_writable, Convert, Merge},
    paths,
};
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

/// PDF 합치기 창에 미리 적어 둘 이름과 자리. 자리를 바꾸면 그 폴더에서 쓸 수 있는 이름을 다시 준다.
#[tauri::command]
pub fn plan_merge(app: Shared, paths: Vec<String>, dest: Option<String>) -> Result<PackPlan> {
    let items = reach_all(&app, &paths)?;
    let dest = dest.map(|dest| reach(&app, &dest)).transpose()?;
    Ok(plan(&items, "pdf", dest, &|dir| change_in(&app, &paths::display(dir)).is_ok()))
}

/// PDF를 `paths`의 차례대로 이어 하나로 만든다.
#[tauri::command]
pub fn merge_pdfs<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    paths: Vec<String>,
    dest: String,
    name: String,
) -> Result<()> {
    let name = file_name(&name, "pdf")?;
    let (items, dest) = (reach_all(&app, &paths)?, change_in(&app, &dest)?);
    items.iter().try_for_each(|item| check_writable(item))?;
    let to = dest.join(&name);
    if paths::exists(&to) {
        return Err(AppError::new(ErrorCode::AlreadyExists, "같은 이름이 이미 있습니다").at(&to));
    }
    app.engine.merge(window.label(), Merge { items, dest, name });
    Ok(())
}

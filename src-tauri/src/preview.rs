//! 미리보기가 쓰는 명령. 읽기만 한다.

use crate::{
    app::Task,
    commands::{asleep, entry_of, reach_anywhere, Shared},
    App,
};
use explorer_core::{
    connections::{percent_decode, Peek},
    error::{AppError, ErrorCode, Result},
    listing::to_path,
    model::{
        Archive, Encoding, Entry, PictureInfo, SheetInfo, TableBlock, TableCell, TableHits, TableInfo, TableOptions,
        TableRow, TableSum, TextPart, WordsPart,
    },
    ops::Care,
    paths,
    preview::{archive, picture, serve, sheets, table::Table, text, thumb, words},
};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{
    http::{header, Response, StatusCode},
    ipc, Runtime, WebviewWindow,
};

/// 펼쳐 둔 표
pub struct OpenTable {
    path: PathBuf,
    table: Table,
}

/// 이미 보고 있는 파일을 이어서 읽는다. 저절로 이어지는 일이라 이것 때문에 접속하지는 않는다.
/// `work`는 읽을 수 있는 자리를 받는다. 압축 파일 안의 것이면 꺼내 둔 파일이고, 서버의 것이면 받아 둔 파일이다.
fn seen<T>(app: &App, path: &Path, mut work: impl FnMut(&Path) -> Result<T>) -> Result<T> {
    if paths::is_remote(path) {
        return app.holds.known(path).ok_or_else(|| asleep(path)).and_then(|file| work(&file));
    }
    if app.connections.peek(path) == Peek::Asleep {
        return Err(asleep(path));
    }
    app.connections.with_login(path, || work(&app.archives.real(path, Care::Glance, &|| false)?))
}

/// 사용자가 미리 보려는 파일의 지금 모습. 연결한 곳이면 먼저 접속하고, 압축 파일 안의 것이면 꺼내고, 서버의 것이면 받는다.
#[tauri::command]
pub fn preview_file<R: Runtime>(window: WebviewWindow<R>, app: Shared, path: String) -> Result<Entry> {
    // 다른 파일로 넘어가면 앞의 것은 그만 받는다.
    let passed = app.glance(window.label());
    let path = reach_anywhere(&app, &path)?;
    if paths::is_remote(&path) {
        return app.holds.take(&app.connections, &path, &passed).map(|(entry, _)| entry);
    }
    app.connections.with_login(&path, || {
        let entry = entry_of(&app, &path)?;
        app.archives.real(&path, Care::Asked, &|| false)?;
        Ok(entry)
    })
}

/// 글자 파일의 한 부분. 처음에는 글자를 적은 방식도 알아낸다.
#[tauri::command]
pub fn preview_text<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    path: String,
    encoding: Option<Encoding>,
    from: u64,
) -> Result<TextPart> {
    let (path, task) = (to_path(&path)?, app.task(window.label(), id));
    seen(&app, &path, |real| text::read(real, encoding, from, &|| task.cancelled()))
}

/// 파일의 한 부분을 그대로 준다. 문서를 푸는 엔진이 필요한 자리만 골라 읽는다.
#[tauri::command]
pub fn preview_bytes(app: Shared, path: String, from: u64, to: u64) -> Result<ipc::Response> {
    /// 한 번에 주는 양
    const MOST: u64 = 16 << 20;
    let path = to_path(&path)?;
    let read = |real: &Path| {
        text::bytes(real, from, to.min(from.saturating_add(MOST))).map_err(|e| AppError::from(e).at(&path))
    };
    seen(&app, &path, read).map(ipc::Response::new)
}

#[tauri::command]
pub fn picture_info(app: Shared, path: String) -> Result<PictureInfo> {
    let path = to_path(&path)?;
    seen(&app, &path, |real| Ok(picture::read(real)))
}

/// 목록에 놓을 축소판(PNG). 만들 수 없는 파일이면 비어 있다.
#[tauri::command]
pub fn thumbnail(app: Shared, path: String, side: u32) -> Result<ipc::Response> {
    let path = to_path(&path)?;
    let made = seen(&app, &path, |real| thumb::make(real, side.clamp(16, 1024)))?;
    Ok(ipc::Response::new(made.unwrap_or_default()))
}

/// 압축 파일에 든 것. 눌러 둔 tar는 끝까지 풀어 보아야 해서 `id`로 그만둘 수 있다.
#[tauri::command]
pub fn list_archive<R: Runtime>(window: WebviewWindow<R>, app: Shared, id: u64, path: String) -> Result<Archive> {
    let (path, task) = (to_path(&path)?, app.task(window.label(), id));
    let secrets = app.archives.secrets();
    seen(&app, &path, |real| archive::list(real, &secrets, &|| task.cancelled()).map_err(|error| error.at(&path)))
}

// ── 표 ────────────────────────────────────────────────────────

/// 모양을 그릴 수 없는 문서의 글
#[tauri::command]
pub fn read_words(app: Shared, path: String) -> Result<Vec<WordsPart>> {
    let path = to_path(&path)?;
    seen(&app, &path, |real| words::read(real))
}

/// 엑셀 파일에 든 시트. 서식까지 그리기에는 너무 큰 시트가 있는지도 알려 준다.
#[tauri::command]
pub fn list_sheets<R: Runtime>(window: WebviewWindow<R>, app: Shared, id: u64, path: String) -> Result<Vec<SheetInfo>> {
    let (path, task) = (to_path(&path)?, app.task(window.label(), id));
    seen(&app, &path, |real| sheets::list(real, &|| task.cancelled()))
}

/// 표를 펼친다. `id`는 화면이 정한 번호이고, 다 보면 `close_table`로 덮는다.
#[tauri::command]
pub fn open_table<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    path: String,
    options: TableOptions,
) -> Result<TableInfo> {
    let (path, task) = (to_path(&path)?, app.task(window.label(), id));
    let table = seen(&app, &path, |real| Table::open(real, &options, &|| task.cancelled()))?;
    // 읽는 동안 화면이 다른 파일로 넘어갔으면 들고 있지 않는다.
    if task.cancelled() {
        return Err(AppError::cancelled());
    }
    let info = table.info();
    app.tables.lock().insert((window.label().to_string(), id), Arc::new(OpenTable { path, table }));
    Ok(info)
}

/// 펼쳐 둔 표에서 하는 일. `task`가 있으면 화면이 그 번호로 그만두게 할 수 있다.
fn with_table<R: Runtime, T>(
    window: &WebviewWindow<R>,
    app: &Arc<App>,
    id: u64,
    task: Option<u64>,
    work: impl Fn(&Table, &dyn Fn() -> bool) -> Result<T>,
) -> Result<T> {
    let open = app.tables.lock().get(&(window.label().to_string(), id)).cloned();
    let open = open.ok_or_else(|| AppError::new(ErrorCode::Changed, "덮은 표입니다"))?;
    let task = task.map(|task| app.task(window.label(), task));
    let cancelled = || task.as_ref().is_some_and(Task::cancelled);
    seen(app, &open.path, |_| work(&open.table, &cancelled))
}

#[tauri::command]
pub fn table_rows<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    from: u32,
    count: u32,
) -> Result<Vec<TableRow>> {
    with_table(&window, &app, id, None, |table, _| table.rows(from, count.min(1000)))
}

#[tauri::command]
pub fn sort_table<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    task: u64,
    column: Option<u32>,
    descending: bool,
) -> Result<()> {
    with_table(&window, &app, id, Some(task), |table, cancelled| table.sort(column, descending, cancelled))
}

#[tauri::command]
pub fn find_in_table<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    task: u64,
    query: String,
    from: u32,
) -> Result<TableHits> {
    with_table(&window, &app, id, Some(task), |table, cancelled| table.find(&query, from, cancelled))
}

#[tauri::command]
pub fn table_hit<R: Runtime>(window: WebviewWindow<R>, app: Shared, id: u64, at: u32) -> Result<Option<TableCell>> {
    with_table(&window, &app, id, None, |table, _| Ok(table.hit(at)))
}

#[tauri::command]
pub fn sum_table<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    task: u64,
    block: TableBlock,
) -> Result<TableSum> {
    with_table(&window, &app, id, Some(task), |table, cancelled| table.sum(block, cancelled))
}

#[tauri::command]
pub fn copy_table<R: Runtime>(
    window: WebviewWindow<R>,
    app: Shared,
    id: u64,
    block: TableBlock,
    titles: bool,
) -> Result<String> {
    with_table(&window, &app, id, None, |table, _| table.copy(block, titles, &|| false))
}

#[tauri::command]
pub fn close_table<R: Runtime>(window: WebviewWindow<R>, app: Shared, id: u64) {
    app.cancel(window.label(), id);
    app.tables.lock().remove(&(window.label().to_string(), id));
}

// ── 그림과 영상 ───────────────────────────────────────────────

/// 그림과 영상을 화면에 바로 내보내는 길. `path`는 화면이 주소에 적은 경로다.
pub fn reply(app: &App, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let path = paths::expand(&percent_decode(path.trim_start_matches('/')));
    let reply = seen(app, &path, |real| serve::serve(real, range));
    let response = Response::builder().header(header::CACHE_CONTROL, "no-store");
    match reply {
        Ok(reply) => {
            let mut response = response.status(reply.status).header(header::ACCEPT_RANGES, "bytes");
            if !reply.kind.is_empty() {
                response = response.header(header::CONTENT_TYPE, reply.kind);
            }
            if let Some(range) = reply.range {
                response = response.header(header::CONTENT_RANGE, range);
            }
            response.body(reply.body)
        }
        Err(_) => response.status(StatusCode::NOT_FOUND).body(Vec::new()),
    }
    .expect("정해진 머리글이라 실패하지 않는다")
}

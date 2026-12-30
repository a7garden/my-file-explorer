//! SFTP, FTP, WebDAV 서버를 쓰는 명령. 디스크처럼 바로 읽을 수 없어서, 이 컴퓨터에 받아서 열고 고치면 다시 올린다.

use crate::{
    app::{emit_to, Task},
    commands::Shared,
    windows::owner,
    App,
};
use explorer_core::{
    connections::Peek,
    error::{guarded, AppError, ErrorCode, Result},
    model::{Asked, CoreEvent, Entry, Question, Resolved, ServerAsks},
    ops::is_partial_name,
    paths, platform,
    remote::Talk,
    search::Finds,
    secret::Secret,
};
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

/// 다른 프로그램으로 연 파일을 고쳤는지 보는 사이
const LOOK: Duration = Duration::from_secs(2);

/// 접속하는 동안 이 창에 묻는다.
pub struct Asker<R: Runtime> {
    window: WebviewWindow<R>,
    app: Arc<App>,
    task: Task,
    id: u64,
}

impl<R: Runtime> Asker<R> {
    pub fn new(window: WebviewWindow<R>, app: &Arc<App>, id: u64) -> Self {
        let task = app.task(window.label(), id);
        Self { window, app: app.clone(), task, id }
    }
}

impl<R: Runtime> Talk for Asker<R> {
    fn cancelled(&self) -> bool {
        self.task.cancelled()
    }

    fn ask(&self, question: Question) -> Result<Secret> {
        let (tell, told) = mpsc::channel();
        self.app.asks.lock().insert((self.window.label().to_string(), self.id), tell);
        let asks = ServerAsks { task: self.id, question };
        emit_to(self.window.app_handle(), self.window.label(), CoreEvent::ServerAsks(asks));
        // 그만두면 답을 받을 길이 없어져 바로 돌아온다.
        let answer = if self.cancelled() { None } else { told.recv().ok().flatten() };
        answer.ok_or_else(AppError::cancelled)
    }
}

/// `ServerAsks`에 답한다. `answer`가 없으면 접속하지 않는다.
#[tauri::command]
pub fn answer_server<R: Runtime>(window: WebviewWindow<R>, app: Shared, task: u64, answer: Option<Secret>) {
    if let Some(tell) = app.asks.lock().remove(&(window.label().to_string(), task)) {
        let _ = tell.send(answer);
    }
}

/// SSH 키 파일을 고르는 창. 키는 대부분 사용자 폴더의 `.ssh`에 있다.
#[tauri::command]
pub fn choose_key<R: Runtime>(window: WebviewWindow<R>) -> Result<Option<String>> {
    let start = paths::expand("~/.ssh");
    let start = if start.is_dir() { start } else { paths::expand("~") };
    Ok(platform::choose_file("SSH 키 파일 고르기", &start, owner(&window))?.map(|path| paths::display(&path)))
}

// ── 보기 ──────────────────────────────────────────────────────

pub fn list(app: &Arc<App>, dir: &Path, quit: &dyn Fn() -> bool) -> Result<Vec<Entry>> {
    let entries = app.connections.far_list(dir, quit)?;
    let (app, dir) = (app.clone(), dir.to_path_buf());
    tauri::async_runtime::spawn_blocking(move || {
        app.connections.measure(&dir);
        app.engine.sweep_far(&dir);
    });
    Ok(entries)
}

/// 경로 입력칸에 적은 서버의 주소. 등록하지 않은 서버면 접속하지 않고 주소라고만 알린다.
pub fn resolve(app: &App, path: &Path, text: &str) -> Result<Resolved> {
    if !app.connections.knows(path) {
        return Ok(Resolved::Address { address: text.trim().to_string() });
    }
    app.connections.far_resolve(path)
}

/// 적는 동안 보여 줄 폴더. 이미 접속해 있을 때만 묻는다.
pub fn look(app: &App, dir: &Path, quit: &dyn Fn() -> bool) -> Option<Vec<Entry>> {
    if app.connections.peek(dir) != Peek::Now {
        return None;
    }
    let is_shown = |entry: &Entry| !entry.hidden && !is_partial_name(&entry.name);
    app.connections.far_list(dir, quit).ok().map(|list| list.into_iter().filter(is_shown).collect())
}

pub fn search(
    app: &Arc<App>,
    task: Task,
    root: PathBuf,
    asked: Option<Asked>,
    include_hidden: bool,
    finds: Arc<Finds>,
) -> Result<()> {
    app.connections.check_far_search(&root, asked.as_ref())?;
    let app = app.clone();
    thread::spawn(move || {
        app.connections.far_search(&root, asked.as_ref(), include_hidden, &|| task.cancelled(), &finds);
    });
    Ok(())
}

// ── 고친 파일 ─────────────────────────────────────────────────

/// 서버에서 받아 다른 프로그램으로 연 파일을 고치면, 그것을 연 창에 알린다. 그 창을 닫았으면 다른 창에 알린다.
pub fn watch<R: Runtime>(handle: AppHandle<R>) {
    let watch = move || loop {
        thread::sleep(LOOK);
        let windows = handle.webview_windows();
        let mut labels: Vec<&String> = windows.keys().filter(|label| *label != crate::windows::GHOST).collect();
        labels.sort();
        // 창이 없으면 알릴 곳이 생길 때까지 기다린다.
        let Some(first) = labels.first() else { continue };
        let app = handle.state::<Arc<App>>();
        let _ = guarded(|| {
            for (window, file) in app.holds.edited() {
                let label = labels.iter().find(|label| **label == &window).unwrap_or(first);
                emit_to(&handle, label, CoreEvent::Edited(file));
            }
        });
    };
    thread::Builder::new().name("edited".into()).spawn(watch).expect("고친 파일을 살피는 스레드를 만들지 못했습니다");
}

/// 고친 파일을 서버에 올린다. 그사이 서버의 파일도 바뀌었으면 `anyway`일 때만 올린다.
#[tauri::command]
pub fn send_edited<R: Runtime>(window: WebviewWindow<R>, app: Shared, id: String, anyway: bool) -> Result<()> {
    let (file, to, sent) = app.holds.send(&app.connections, &id, anyway)?;
    let after = app.inner().clone();
    app.engine.upload_over(window.label(), file, to, move |is_whole| {
        after.holds.sent(&after.connections, &id, sent, is_whole);
    });
    Ok(())
}

#[tauri::command]
pub fn leave_edited(app: Shared, id: String) {
    app.holds.leave(&id);
}

/// 서버에 있는 것으로는 할 수 없는 일
pub fn not_here(path: &Path) -> AppError {
    AppError::new(ErrorCode::Unsupported, "서버에 있는 채로는 할 수 없습니다. 먼저 이 컴퓨터로 복사해 주세요").at(path)
}

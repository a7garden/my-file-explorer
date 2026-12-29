//! 앞에서부터 차례대로만 읽히는 압축 파일.
//!
//! zip은 어느 파일이든 바로 찾아가 풀 수 있지만, 7z나 rar, 눌러 둔 tar는 여러 파일을 이어 붙여 눌러 두어서 앞의 것부터 풀어야 한다.
//! 푸는 일은 딴 스레드에 맡기고, 나오는 것을 차례대로 받아 적는다. 받는 쪽이 늦으면 푸는 쪽도 기다린다.

use super::{
    formats::{Kind, Trouble},
    Entry,
};
use crate::{
    error::{AppError, Result},
    secret::Secret,
};
use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender},
        Arc,
    },
    thread,
    time::Duration,
};

/// 한 번에 건네는 양
const CHUNK: usize = 256 << 10;
/// 받는 쪽이 늦을 때 쌓아 두는 수
const AHEAD: usize = 16;
/// 아무것도 오지 않을 때 그만두라고 했는지 보는 사이
const BEAT: Duration = Duration::from_millis(100);

/// 푸는 스레드가 보내는 것. 앞의 숫자는 몇 번째 파일인지다.
enum Message {
    Data(usize, Vec<u8>),
    Done(usize, Result<(), Trouble>),
    /// 더 풀 수 없다. 아직 오지 않은 것은 모두 이 까닭으로 풀지 못한다
    End(Trouble),
}

/// 푸는 쪽이 쥐고 있는 끝
#[derive(Clone)]
pub struct Pipe {
    out: SyncSender<Message>,
    is_over: Arc<AtomicBool>,
}

impl Pipe {
    /// 받는 쪽이 그만두었는지
    pub fn is_over(&self) -> bool {
        self.is_over.load(Ordering::Relaxed)
    }

    pub fn done(&self, at: usize, result: Result<(), Trouble>) {
        let _ = self.out.send(Message::Done(at, result));
    }

    /// `at`번째 파일을 적을 곳. `tells`면 다 적고 `flush`할 때 끝났다고 알린다.
    pub fn tap(&self, at: usize, tells: bool) -> Tap {
        Tap { pipe: self.clone(), at: Some(at), tells }
    }

    /// 풀어서 버릴 것을 적을 곳
    pub fn drain(&self) -> Tap {
        Tap { pipe: self.clone(), at: None, tells: false }
    }
}

pub struct Tap {
    pipe: Pipe,
    at: Option<usize>,
    tells: bool,
}

impl Write for Tap {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let gone = || io::Error::new(io::ErrorKind::BrokenPipe, "그만두었습니다");
        if self.pipe.is_over() {
            return Err(gone());
        }
        let Some(at) = self.at else { return Ok(data.len()) };
        let part = &data[..data.len().min(CHUNK)];
        if !part.is_empty() {
            self.pipe.out.send(Message::Data(at, part.to_vec())).map_err(|_| gone())?;
        }
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(at) = self.at.filter(|_| std::mem::take(&mut self.tells)) {
            self.pipe.done(at, Ok(()));
        }
        Ok(())
    }
}

/// 차례대로 풀리고 있는 압축 파일 하나
pub struct Stream {
    path: PathBuf,
    kind: Kind,
    /// 풀 것들. 나머지는 건너뛴다
    wanted: BTreeSet<usize>,
    run: Option<Run>,
}

struct Run {
    messages: Receiver<Message>,
    is_over: Arc<AtomicBool>,
    /// 여기부터는 아직 받기 시작하지 않았다
    next: usize,
    trouble: Option<Trouble>,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

impl Stream {
    pub fn new(path: PathBuf, kind: Kind, entries: &[Entry]) -> Self {
        let mut stream = Self { path, kind, wanted: BTreeSet::new(), run: None };
        stream.expect(entries.iter());
        stream
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// 앞으로 이것들만 푼다.
    pub fn expect<'a>(&mut self, entries: impl Iterator<Item = &'a Entry>) {
        self.wanted = entries.filter(|entry| entry.size > 0).map(|entry| entry.at).collect();
        self.run = None;
    }

    /// 다음에 풀 때 처음부터 다시 읽는다.
    pub fn restart(&mut self) {
        self.run = None;
    }

    fn start(&mut self, from: usize, secret: Option<&Secret>) {
        let (out, messages) = sync_channel(AHEAD);
        let is_over = Arc::new(AtomicBool::new(false));
        let pipe = Pipe { out, is_over: is_over.clone() };
        let wanted: BTreeSet<_> = self.wanted.range(from..).copied().chain([from]).collect();
        let (path, kind, secret) = (self.path.clone(), self.kind, secret.cloned());
        thread::spawn(move || {
            if let Err(trouble) = kind.run(&path, secret.as_ref(), &wanted, &pipe) {
                let _ = pipe.out.send(Message::End(trouble));
            }
        });
        self.run = Some(Run { messages, is_over, next: from, trouble: None });
    }

    /// 파일 하나를 받아 `out`에 적는다. 앞에서부터 차례로 부르면 한 번에 이어서 푼다.
    pub fn unpack(
        &mut self,
        entry: &Entry,
        secret: Option<&Secret>,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64) -> bool,
    ) -> Result<(), Trouble> {
        // 빈 파일은 풀 것이 없다. 형식에 따라서는 어디에 있는지도 적혀 있지 않다.
        if entry.size == 0 {
            return Ok(());
        }
        if !self.run.as_ref().is_some_and(|run| run.next <= entry.at) {
            self.start(entry.at, secret);
        }
        let run = self.run.as_mut().expect("방금 시작했다");
        run.next = entry.at + 1;
        if let Some(trouble) = &run.trouble {
            return Err(trouble.clone());
        }
        let mut done = 0;
        loop {
            match run.messages.recv_timeout(BEAT) {
                Ok(Message::Data(at, data)) if at == entry.at => {
                    done += data.len() as u64;
                    // 몇 바이트짜리라고 적어 두고 디스크를 가득 채우는 것도 있다.
                    if done > entry.size {
                        self.run = None;
                        return Err(Trouble::Damaged);
                    }
                    out.write_all(&data).map_err(|error| Trouble::Failed(error.into()))?;
                    if !progress(done) {
                        self.run = None;
                        return Err(Trouble::Failed(AppError::cancelled()));
                    }
                }
                Ok(Message::Done(at, result)) if at == entry.at => {
                    return result.and(if done == entry.size { Ok(()) } else { Err(Trouble::Damaged) });
                }
                // 앞에서 받다가 그만둔 파일의 나머지가 오거나, 이 파일이 나올 때까지 앞의 것을 풀고 있다.
                Ok(Message::Data(..) | Message::Done(..)) | Err(RecvTimeoutError::Timeout) => {
                    if !progress(done) {
                        self.run = None;
                        return Err(Trouble::Failed(AppError::cancelled()));
                    }
                }
                Ok(Message::End(trouble)) => {
                    run.trouble = Some(trouble.clone());
                    return Err(trouble);
                }
                Err(RecvTimeoutError::Disconnected) => {
                    run.trouble = Some(Trouble::Damaged);
                    return Err(Trouble::Damaged);
                }
            }
        }
    }
}

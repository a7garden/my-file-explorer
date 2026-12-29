//! 자리를 옮겨도 읽어 둔 것을 버리지 않는 읽기.

use super::split::Joined;
use std::io::{self, Read, Seek, SeekFrom};

const HELD: usize = 256 << 10;

/// zip은 파일마다 앞머리로 자리를 옮겨 가며 읽는다. 표준 라이브러리의 버퍼는 그때마다 읽어 둔 것을 버려서,
/// 작은 파일이 많으면 같은 곳을 거듭 읽는다.
pub struct Window {
    file: Joined,
    /// 다음에 읽을 자리
    at: u64,
    held: Box<[u8]>,
    /// 읽어 둔 것이 파일의 어디부터인지, 얼마만큼인지
    from: u64,
    filled: usize,
}

impl Window {
    pub fn new(file: Joined) -> Self {
        Self { file, at: 0, held: vec![0; HELD].into(), from: 0, filled: 0 }
    }

    pub fn size(&self) -> u64 {
        self.file.size()
    }

    fn fill(&mut self) -> io::Result<()> {
        (self.from, self.filled) = (self.at, 0);
        self.file.seek(SeekFrom::Start(self.at))?;
        self.filled = self.file.read(&mut self.held)?;
        Ok(())
    }
}

impl Read for Window {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.at < self.from || self.at >= self.from + self.filled as u64 {
            self.fill()?;
        }
        let ready = &self.held[(self.at - self.from) as usize..self.filled];
        let read = ready.len().min(out.len());
        out[..read].copy_from_slice(&ready[..read]);
        self.at += read as u64;
        Ok(read)
    }
}

impl Seek for Window {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.size().checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_same_as_the_file_wherever_it_goes() {
        let bytes: Vec<u8> = (0..HELD * 3 + 77).map(|i| (i * 7 + i / 251) as u8).collect();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("자료");
        std::fs::write(&path, &bytes).unwrap();
        let mut window = Window::new(Joined::open(&path).unwrap());
        let mut at = 0;
        for step in 0..4000usize {
            at = (at * 31 + step * 7919) % (bytes.len() + 10);
            assert_eq!(window.seek(SeekFrom::Start(at as u64)).unwrap(), at as u64);
            let mut out = vec![0; step * 13 % 5000];
            let read = window.read(&mut out).unwrap();
            assert_eq!(out[..read], bytes[at.min(bytes.len())..][..read]);
            assert!(read > 0 || out.is_empty() || at >= bytes.len());
        }
        window.seek(SeekFrom::End(-5)).unwrap();
        let mut rest = Vec::new();
        window.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, bytes[bytes.len() - 5..]);
        assert!(window.seek(SeekFrom::Current(-(bytes.len() as i64) - 1)).is_err());
        window.seek(SeekFrom::Start(0)).unwrap();
        rest.clear();
        window.read_to_end(&mut rest).unwrap();
        assert!(rest == bytes);
    }
}

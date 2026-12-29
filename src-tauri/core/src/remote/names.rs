//! 서버가 이름을 적은 방식. 대부분 UTF-8이고, 오래된 서버는 한글을 CP949로 적는다.

use super::spot::BACKSLASH;
use encoding_rs::EUC_KR;
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    sync::atomic::{AtomicBool, Ordering},
};

/// 받은 이름을 그대로 다시 보낼 수 있게 기억해 둔다.
#[derive(Default)]
pub struct Names {
    /// UTF-8이 아니었던 이름마다 받은 그대로의 바이트
    raw: Mutex<HashMap<String, Vec<u8>>>,
    /// UTF-8을 쓴다고 알린 서버. 새로 짓는 이름도 UTF-8로 적는다
    pub is_modern: AtomicBool,
    is_korean: AtomicBool,
}

impl Names {
    pub fn read(&self, bytes: &[u8]) -> String {
        let text = match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => {
                let (text, _, is_broken) = EUC_KR.decode(bytes);
                self.is_korean.fetch_or(!is_broken, Ordering::Relaxed);
                let text = text.replace('\\', &BACKSLASH.to_string());
                self.raw.lock().insert(text.clone(), bytes.to_vec());
                return text;
            }
        };
        if text.contains('\\') {
            text.replace('\\', &BACKSLASH.to_string())
        } else {
            text
        }
    }

    /// 서버에 보낼 경로
    pub fn write(&self, path: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(path.len());
        for (index, name) in path.split('/').enumerate() {
            if index > 0 {
                out.push(b'/');
            }
            if name.is_ascii() {
                out.extend_from_slice(name.as_bytes());
                continue;
            }
            if let Some(raw) = self.raw.lock().get(name) {
                out.extend_from_slice(raw);
                continue;
            }
            let name = name.replace(BACKSLASH, "\\");
            if self.is_korean.load(Ordering::Relaxed) && !self.is_modern.load(Ordering::Relaxed) {
                let (bytes, _, is_broken) = EUC_KR.encode(&name);
                if !is_broken {
                    out.extend_from_slice(&bytes);
                    continue;
                }
            }
            out.extend_from_slice(name.as_bytes());
        }
        out
    }
}

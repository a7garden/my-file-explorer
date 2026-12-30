//! 사진의 형식과 크기를 바꾸고, 사진과 PDF를 하나로 묶고, PDF에서 쪽을 빼낸다. 원본은 읽기만 하고 늘 새 파일을 만든다.

pub mod pages;
pub mod pdf;
pub(crate) mod photos;
pub mod picture;

use std::thread;

/// 이보다 큰 사진은 여럿을 함께 풀지 않는다
const HUGE: u64 = 24 << 20;

/// 앞에서부터 몇 장을 함께 풀지. 큰 사진은 푸는 동안 메모리를 수백 MB씩 쓴다.
pub fn at_once(sizes: impl Iterator<Item = u64>) -> usize {
    let most = thread::available_parallelism().map_or(1, |cores| (cores.get() / 2).clamp(1, 4));
    // 아주 큰 것은 한 장으로도 몇 GB를 쓰므로 하나씩 한다.
    sizes.take(most).take_while(|size| *size < HUGE).count().max(1)
}

//! 제목 줄을 직접 그린 창이 Windows와 어긋나지 않게 한다.
//!
//! 하나는 최대화 버튼이다. Windows 11은 최대화 버튼에 마우스를 올리면 창을 나누어 놓을 자리들을 보여 준다. 마우스가 그 버튼 위에 있는지는
//! 창에 물어서 아는데, 웹뷰가 창을 통째로 덮고 있어 물음이 창까지 오지 않는다. 그래서 버튼 위에 보이지 않는 작은 창을
//! 놓고 거기서 답한다. 마우스도 이 창이 받으므로, 버튼은 여기서 알려 주는 대로 모습을 바꾸고 일을 한다.
//!
//! 다른 하나는 메뉴 키다. Alt나 F10만 눌렀다 떼면 Windows는 창의 메뉴에서 고르기를 기다린다. 이 앱의 창에는 보여 줄 메뉴가
//! 없어 아무것도 나오지 않는데, 다음에 누르는 것은 그 메뉴가 가져가고, 키를 넘긴 웹뷰는 다 고를 때까지 멈춰 화면이 얼어붙는다.

use super::registry;
use crate::model::{ButtonArea, MaxButton};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{LazyLock, Once},
};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, Registry::HKEY_LOCAL_MACHINE},
        UI::{
            HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
            Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, FindWindowExW, GetClientRect, GetParent, GetWindowLongPtrW,
                GetWindowRect, IsZoomed, LoadCursorW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, CREATESTRUCTW,
                CS_DBLCLKS, GWLP_USERDATA, HTMAXBUTTON, HTTRANSPARENT, HWND_TOP, IDC_ARROW, SC_KEYMENU, SM_CYFRAME,
                SWP_NOACTIVATE, SWP_NOOWNERZORDER, WINDOW_EX_STYLE, WM_ERASEBKGND, WM_NCCREATE, WM_NCDESTROY,
                WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
                WM_SYSCOMMAND, WNDCLASSW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
            },
        },
    },
};

/// Alt나 F10만 눌렀을 때 창의 메뉴로 들어가지 않게 한다. Alt+스페이스바로 여는 창 메뉴는 그대로 둔다. 그 창을 만든 스레드에서 부른다.
pub fn skip_menu_keys(window: isize) {
    unsafe extern "system" fn skip(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        // 뒤의 네 자리는 Windows가 따로 쓴다. 함께 누른 글자가 있으면 `lparam`에 들어 있다.
        let command = wparam.0 as u32 & 0xFFF0;
        if message == WM_SYSCOMMAND && command == SC_KEYMENU && lparam.0 == 0 {
            return LRESULT(0);
        }
        unsafe { DefSubclassProc(window, message, wparam, lparam) }
    }
    let _ = unsafe { SetWindowSubclass(HWND(window as *mut _), Some(skip), 1, 0) };
}

const CLASS: PCWSTR = w!("MyFileExplorer.MaximizeButton");

struct Cover {
    area: Cell<ButtonArea>,
    now: Cell<MaxButton>,
    tell: Box<dyn Fn(MaxButton)>,
}

/// 최대화 버튼에서 화면 나누기를 보여 주는 Windows인지. 그 전의 Windows에서는 버튼을 덮을 까닭이 없다.
fn offers_layouts() -> bool {
    const WINDOWS_11: u32 = 22000;
    static OFFERS: LazyLock<bool> = LazyLock::new(|| {
        let version = registry::open(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let build = version.and_then(|key| registry::text(*key, "CurrentBuild")).and_then(|build| build.parse().ok());
        build.is_some_and(|build: u32| build >= WINDOWS_11)
    });
    *OFFERS
}

/// 창의 최대화 버튼을 덮는다. 이미 덮어 두었으면 자리만 고친다. 그 창을 만든 스레드에서 부른다.
pub fn cover_maximize(owner: isize, area: ButtonArea, tell: impl Fn(MaxButton) + 'static) {
    if offers_layouts() {
        cover(HWND(owner as *mut _), area, tell);
    }
}

/// 창의 크기나 배율이 바뀌면 부른다. 버튼은 늘 오른쪽 끝에서 같은 만큼 떨어져 있다.
pub fn follow_maximize(owner: isize) {
    let owner = HWND(owner as *mut _);
    if let Some(window) = cover_of(owner) {
        place(owner, window);
    }
}

pub(super) fn cover_of(owner: HWND) -> Option<HWND> {
    unsafe { FindWindowExW(Some(owner), None, CLASS, None) }.ok()
}

pub(super) fn cover(owner: HWND, area: ButtonArea, tell: impl Fn(MaxButton) + 'static) {
    if let Some(window) = cover_of(owner) {
        if let Some(cover) = held(window) {
            cover.area.set(area);
        }
        return place(owner, window);
    }
    static KNOWN: Once = Once::new();
    let program = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    KNOWN.call_once(|| {
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(answer),
            hInstance: program.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };
    });
    let cover = Rc::new(Cover { area: Cell::new(area), now: Cell::new(MaxButton::Away), tell: Box::new(tell) });
    let made = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            None,
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(owner),
            None,
            Some(program.into()),
            // `WM_NCCREATE`에서 하나 더 잡아 두고, 창이 사라질 때 놓는다.
            Some(Rc::as_ptr(&cover).cast()),
        )
    };
    if let Ok(window) = made {
        place(owner, window);
    }
}

/// 웹뷰보다 위에, 버튼과 같은 자리에 놓는다.
fn place(owner: HWND, window: HWND) {
    let Some(cover) = held(window) else { return };
    let area = cover.area.get();
    let scale = unsafe { f64::from(GetDpiForWindow(owner)) / 96.0 };
    let real = |size: f64| (size * scale).round() as i32;
    let (right, top) = (real(area.right), real(area.top));
    let (width, height) = (real(area.right + area.width) - right, real(area.top + area.height) - top);
    let mut inside = RECT::default();
    unsafe {
        if GetClientRect(owner, &mut inside).is_ok() {
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            let _ = SetWindowPos(window, Some(HWND_TOP), inside.right - right - width, top, width, height, flags);
        }
    }
}

/// 이 창이 들고 있는 것. 일하는 사이에 창이 사라져도 쓰던 것은 남도록 하나 더 잡는다.
fn held(window: HWND) -> Option<Rc<Cover>> {
    let cover = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Cover;
    (!cover.is_null()).then(|| unsafe {
        Rc::increment_strong_count(cover);
        Rc::from_raw(cover)
    })
}

impl Cover {
    /// 밖에 있던 마우스가 들어왔으면, 나갈 때 알려 달라고 한다. 움직이지 않고 바로 누르기도 한다.
    fn enter(&self, window: HWND) {
        if self.now.get() == MaxButton::Away {
            let mut leave = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut leave) };
            self.turn(MaxButton::Over);
        }
    }

    fn turn(&self, now: MaxButton) {
        if self.now.replace(now) != now {
            (self.tell)(now);
        }
    }
}

/// 창의 맨 위 가장자리는 버튼 위에서도 창의 크기를 바꾸는 데 쓴다. 화면을 꽉 채운 창에는 가장자리가 없다.
fn is_edge(window: HWND, y: i32) -> bool {
    let mut outside = RECT::default();
    unsafe {
        let Ok(owner) = GetParent(window) else { return false };
        let edge = GetSystemMetricsForDpi(SM_CYFRAME, GetDpiForWindow(owner));
        !IsZoomed(owner).as_bool() && GetWindowRect(owner, &mut outside).is_ok() && y < outside.top + edge
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        unsafe {
            let cover = (*(lparam.0 as *const CREATESTRUCTW)).lpCreateParams as *const Cover;
            Rc::increment_strong_count(cover);
            SetWindowLongPtrW(window, GWLP_USERDATA, cover as isize);
        }
    } else if let Some(cover) = held(window) {
        match message {
            WM_NCHITTEST => {
                let edge = is_edge(window, i32::from((lparam.0 >> 16) as i16));
                return LRESULT(if edge { HTTRANSPARENT as isize } else { HTMAXBUTTON as isize });
            }
            WM_NCMOUSEMOVE => {
                cover.enter(window);
                return LRESULT(0);
            }
            WM_NCMOUSELEAVE => {
                cover.turn(MaxButton::Away);
                return LRESULT(0);
            }
            // Windows에 넘기면 옛 모양의 버튼을 그 자리에 그린다.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                cover.enter(window);
                cover.turn(MaxButton::Down);
                return LRESULT(0);
            }
            WM_NCLBUTTONUP => {
                // 다른 데서 누른 채 와서 뗀 것은 이 버튼을 누른 것이 아니다.
                if cover.now.get() == MaxButton::Down {
                    cover.turn(MaxButton::Click);
                    cover.now.set(MaxButton::Over);
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCDESTROY => unsafe {
                SetWindowLongPtrW(window, GWLP_USERDATA, 0);
                Rc::decrement_strong_count(Rc::as_ptr(&cover));
            },
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

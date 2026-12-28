//! Windows가 만들어 두는 검색 색인. 원래 탐색기의 찾기가 쓰는 것과 같고, 관리자 권한이 없어도 물을 수 있다.
//!
//! 색인이 꺼져 있거나 답하지 않으면 아무것도 모르는 것으로 본다. 그러면 직접 찾은 것만 나온다.

use super::{com, registry};
use crate::{model::Asked, paths, search::question};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::Metadata,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, BSTR, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::E_FAIL,
        Storage::FileSystem::FILE_ATTRIBUTE_NOT_CONTENT_INDEXED,
        System::{
            Com::{
                CLSIDFromProgID, CoCreateInstance, IDispatch, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER,
                DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPATCH_PROPERTYPUT, DISPPARAMS,
            },
            Ole::DISPID_PROPERTYPUT,
            Registry::HKEY_CLASSES_ROOT,
            Search::{
                CSearchManager, ISearchCrawlScopeManager, ISearchManager, CATALOG_STATUS_IDLE,
                CATALOG_STATUS_INCREMENTAL_CRAWL, CATALOG_STATUS_PROCESSING_NOTIFICATIONS,
            },
            Variant::VARIANT,
        },
    },
};

const PROVIDER: &str = "Provider=Search.CollatorDSO;Extended Properties='Application=Windows';";
/// 한 번에 받아 오는 줄 수
const PAGE: i32 = 500;
/// 색인이 바빠도 이만큼만 기다린다(초).
const PATIENCE: i32 = 5;
/// 파일에서 글을 꺼내는 것(IFilter)의 번호
const FILTER: &str = "{89BCB740-6119-101A-BCB7-00DD010655AF}";
/// 이름과 날짜만 색인에 넣기로 한 확장자에 붙는, 아무것도 꺼내지 않는 것
const NO_FILTER: &str = "{C3278E90-BEA7-11CD-B579-08002B30BFEB}";

/// 이름으로 부르는 옛 방식의 물건
struct Object(IDispatch);

impl Object {
    fn new(name: PCWSTR) -> windows::core::Result<Self> {
        unsafe { CoCreateInstance(&CLSIDFromProgID(name)?, None, CLSCTX_INPROC_SERVER).map(Self) }
    }

    fn invoke(&self, name: &str, how: DISPATCH_FLAGS, args: Vec<VARIANT>) -> windows::core::Result<VARIANT> {
        let name = HSTRING::from(name);
        // 뒤에서부터 넘긴다.
        let mut args: Vec<VARIANT> = args.into_iter().rev().collect();
        let mut put = DISPID_PROPERTYPUT;
        let (mut id, mut out) = (0, VARIANT::default());
        let mut given = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        if how == DISPATCH_PROPERTYPUT {
            (given.rgdispidNamedArgs, given.cNamedArgs) = (&mut put, 1);
        }
        unsafe {
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)?;
            self.0.Invoke(id, &GUID::zeroed(), 0, how, &given, Some(&mut out), None, None)?;
        }
        Ok(out)
    }
}

/// 맞는 것을 하나씩 `found`에 넘긴다. 거짓을 돌려주면 그만둔다. 색인이 아는 것을 모두 넘겼으면 참이다.
pub fn ask(asked: &Asked, root: Option<&Path>, most: usize, found: &mut dyn FnMut(PathBuf) -> bool) -> bool {
    let mut count = 0;
    let done = com(|| {
        ask_in(&question(asked, root, most), &mut |path| {
            count += 1;
            found(path)
        })
    });
    // `most`개를 채웠으면 더 있는데 잘린 것일 수 있다.
    done.is_ok() && count < most
}

fn ask_in(question: &str, found: &mut dyn FnMut(PathBuf) -> bool) -> windows::core::Result<()> {
    let connection = Object::new(w!("ADODB.Connection"))?;
    connection.invoke("CommandTimeout", DISPATCH_PROPERTYPUT, vec![VARIANT::from(PATIENCE)])?;
    connection.invoke("Open", DISPATCH_METHOD, vec![VARIANT::from(PROVIDER)])?;
    let rows = connection.invoke("Execute", DISPATCH_METHOD, vec![VARIANT::from(question)])?;
    let rows = Object(IDispatch::try_from(&rows)?);
    while !bool::try_from(&rows.invoke("EOF", DISPATCH_PROPERTYGET, vec![])?)? {
        // 줄마다 주소 하나를 적어 달라고 한다. 이름에는 줄바꿈을 쓸 수 없다.
        let how = ["\t", "\n", ""].map(VARIANT::from);
        let args = [VARIANT::from(2), VARIANT::from(PAGE)].into_iter().chain(how).collect();
        let text = BSTR::try_from(&rows.invoke("GetString", DISPATCH_METHOD, args)?)?.to_string();
        for url in text.lines() {
            let path = url.strip_prefix("file:").ok_or(E_FAIL)?.replace('/', "\\");
            if !found(PathBuf::from(path)) {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// 색인이 안의 글까지 아는 문서인지 알려 준다.
pub struct Covered {
    scope: Option<ISearchCrawlScopeManager>,
    filters: RefCell<HashMap<String, bool>>,
}

impl Covered {
    pub fn new() -> Self {
        Self { scope: com(crawled).ok(), filters: RefCell::default() }
    }

    /// 색인에 넣는 폴더인지
    pub fn holds(&self, dir: &Path) -> bool {
        let Some(scope) = &self.scope else { return false };
        let url = HSTRING::from(format!("file:///{}\\", paths::display(dir).trim_end_matches('\\')));
        unsafe { scope.IncludedInCrawlScope(&url) }.is_ok_and(|is_in| is_in.as_bool())
    }

    /// Windows가 안의 글을 읽을 줄 아는 확장자이고, 이 파일만 따로 빼 두지 않았는지
    pub fn reads(&self, ext: &str, meta: &Metadata) -> bool {
        meta.file_attributes() & FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0 == 0
            && *self.filters.borrow_mut().entry(ext.to_string()).or_insert_with(|| has_filter(ext))
    }
}

/// 색인을 다 만들어 두었을 때만 믿는다. 만드는 중이거나 멈춰 있으면 빠진 것이 있을 수 있다.
fn crawled() -> windows::core::Result<ISearchCrawlScopeManager> {
    unsafe {
        let manager: ISearchManager = CoCreateInstance(&CSearchManager, None, CLSCTX_LOCAL_SERVER)?;
        let catalog = manager.GetCatalog(w!("SystemIndex"))?;
        let (mut status, mut why) = Default::default();
        catalog.GetCatalogStatus(&mut status, &mut why)?;
        let whole = [CATALOG_STATUS_IDLE, CATALOG_STATUS_INCREMENTAL_CRAWL, CATALOG_STATUS_PROCESSING_NOTIFICATIONS];
        if !whole.contains(&status) {
            return Err(E_FAIL.into());
        }
        catalog.GetCrawlScopeManager()
    }
}

fn has_filter(ext: &str) -> bool {
    let text = |path: &str| registry::open(HKEY_CLASSES_ROOT, path).and_then(|key| registry::text(*key, ""));
    text(&format!(".{ext}\\PersistentHandler"))
        .and_then(|handler| text(&format!("CLSID\\{handler}\\PersistentAddinsRegistered\\{FILTER}")))
        .is_some_and(|filter| !filter.eq_ignore_ascii_case(NO_FILTER))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 색인에 무엇이 들었는지는 컴퓨터마다 달라서, 묻고 답을 받는 길이 막히지 않는지만 본다.
    #[test]
    fn the_index_answers_with_paths() {
        if crate::platform::on_wine() {
            return;
        }
        let covered = Covered::new();
        assert!(!covered.holds(Path::new(r"Z:\없는 폴더")));
        assert!(has_filter("txt") && !has_filter("없는확장자"));
        let mut found = Vec::new();
        let is_whole = ask(&Asked { name: "a".into(), ..Default::default() }, None, 20, &mut |path| {
            found.push(path);
            true
        });
        assert!(found.len() <= 20 && !(is_whole && found.len() == 20));
        // 물을 수 없는 말이면 다 답한 것이 아니다.
        assert!(!ask(&Asked { inside: "---".into(), ..Default::default() }, None, 20, &mut |_| true));
        assert!(found.iter().all(|path| path.is_absolute()), "{found:?}");
    }
}

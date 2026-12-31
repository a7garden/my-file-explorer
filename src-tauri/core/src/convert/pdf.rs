//! 사진과 PDF 여러 개를 PDF 하나로 묶는다.
//!
//! 쪽만 옮기지 않고 링크, 목차, 적어 넣은 양식, 첨부한 파일, 켜고 끄는 층까지 함께 잇는다. 하나라도 빠질 것 같으면 묶지
//! 않고 까닭을 알린다.

use super::{
    at_once,
    photos::{self, Photo},
};
use crate::{
    archive::pack::Progress,
    error::{AppError, ErrorCode, Result},
    paths,
};
use lopdf::{
    dictionary, text_string, xref::XrefEntry, Dictionary, Document, LoadOptions, Object, ObjectId, Permissions, Stream,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

/// 나무처럼 이어진 목록을 따라 내려가는 깊이. 이보다 깊으면 잘못 만든 파일이다
pub(super) const DEEPEST: usize = 64;

/// 이보다 큰 PDF는 읽지도 만들지도 않는다. 통째로 들고 있어야 해서 컴퓨터가 느려지고, 4GB부터는 안의 자리를 적지도 못한다
const MOST: u64 = 2 << 30;

/// 쪽마다 따로 적지 않고 위에서 물려받을 수 있는 것
const INHERITED: [&[u8]; 4] = [b"MediaBox", b"CropBox", b"Resources", b"Rotate"];

/// PDF인지. 나머지는 사진으로 읽는다.
fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// `files`를 차례대로 이어 `to`에 적는다. 사진은 `turns`만큼 오른쪽으로 돌려 한 쪽에 `per`장씩 놓는다.
/// 하나라도 묶을 수 없으면 적지 않고, 그 파일과 까닭을 돌려준다.
pub fn merge(
    files: &[PathBuf],
    turns: &[u8],
    per: usize,
    to: &Path,
    progress: Progress,
) -> Result<Vec<(PathBuf, AppError)>> {
    let documents = files.iter().filter(|path| is_pdf(path));
    let mut size: u64 = documents.map(|path| path.metadata().map_or(0, |meta| meta.len())).sum();
    fits(size)?;
    // 사진만 묶을 때는 `IMG_0001` 같은 이름만 늘어놓게 되어 목차를 만들지 않는다.
    let has_titles = files.iter().any(|path| is_pdf(path));
    let (mut merged, mut failed) = (Merged::new(), Vec::new());
    // 다음 쪽에 놓으려고 모으는 사진과 그 이름
    let mut sheet = Vec::new();
    let mut at = 0;
    while at < files.len() {
        if !progress(at, 0) {
            return Err(AppError::cancelled());
        }
        let photos = files[at..].iter().take_while(|path| !is_pdf(path));
        let count = at_once(photos.map(|path| path.metadata().map_or(0, |meta| meta.len())));
        let turn = |at: usize| turns.get(at).copied().unwrap_or(0);
        let list: Vec<_> = (at..at + count).map(|at| (files[at].as_path(), turn(at))).collect();
        at += count;
        // 묶을 수 없는 것이 있으면, 또 무엇이 그런지만 마저 본다.
        if is_pdf(list[0].0) {
            match open(list[0].0, "합칠 수 없습니다") {
                Ok(document) if failed.is_empty() => {
                    merged.add_sheet(&mut sheet, per, has_titles);
                    merged.add(document, Some(stem(list[0].0)));
                }
                Ok(_) => {}
                Err(error) => fail(&mut failed, list[0].0, error)?,
            }
            continue;
        }
        let read = photos::read_all(&list, photos::longest(per), &mut || progress(at - count, 0));
        for (&(path, _), read) in list.iter().zip(read) {
            for photo in read.or_else(|error| fail(&mut failed, path, error).map(|()| Vec::new()))? {
                if failed.is_empty() {
                    size += photo.weight();
                    fits(size)?;
                    sheet.push((photo, stem(path)));
                }
                if sheet.len() >= per {
                    merged.add_sheet(&mut sheet, per, has_titles);
                }
            }
        }
    }
    if !failed.is_empty() {
        return Ok(failed);
    }
    merged.add_sheet(&mut sheet, per, has_titles);
    // 적는 동안에는 멈출 수 없다. 멈추라고 한 것은 여기서 본다.
    if !progress(files.len().saturating_sub(1), 0) {
        return Err(AppError::cancelled());
    }
    merged.write(to)?;
    Ok(failed)
}

/// 만들 PDF가 다룰 수 있는 크기인지
fn fits(size: u64) -> Result<()> {
    if size > MOST {
        return Err(AppError::unsupported("만들 PDF가 2GB를 넘습니다. 나누어 만들어 주세요"));
    }
    Ok(())
}

/// 묶을 수 없는 파일을 적어 둔다. 디스크가 빠졌으면 돌아온 다음에 처음부터 다시 한다.
fn fail(failed: &mut Vec<(PathBuf, AppError)>, path: &Path, error: AppError) -> Result<()> {
    if matches!(error.code, ErrorCode::Disconnected | ErrorCode::Cancelled) {
        return Err(error.at(path));
    }
    failed.push((path.to_path_buf(), error.at(path)));
    Ok(())
}

/// 목차에 적을 이름
fn stem(path: &Path) -> String {
    paths::split_name(&paths::file_name(path), false).0.to_string()
}

/// 빠짐없이 읽은 문서. 다루면 안 되거나 다룰 수 없으면 `cannot`으로 끝나는 까닭을 돌려준다.
pub(super) fn open(path: &Path, cannot: &str) -> Result<Document> {
    let because = |why: &str| AppError::unsupported(format!("{why} {cannot}"));
    // 읽지 못하는 까닭이 파일의 내용인지 디스크인지 가린다.
    let file = File::open(path)?;
    if file.metadata()?.len() > MOST {
        return Err(because("2GB가 넘어"));
    }
    let document = Document::load_from(file).map_err(|error| match error {
        lopdf::Error::IO(error) if error.raw_os_error().is_some() => error.into(),
        _ => AppError::unsupported("손상되었거나 PDF가 아니라서 읽을 수 없습니다"),
    })?;
    // 잠금을 풀었으면 이 표시가 지워진다.
    if document.trailer.has(b"Encrypt") {
        return Err(because("암호가 걸려 있어"));
    }
    if let Some(lock) = &document.encryption_state {
        if !lock.permissions().intersects(Permissions::MODIFIABLE | Permissions::ASSEMBLABLE) {
            return Err(because("고치지 못하게 막아 둔 문서라"));
        }
    }
    if document.catalog().is_ok_and(|catalog| catalog.get(b"NeedsRendering").and_then(Object::as_bool).unwrap_or(false))
    {
        return Err(because("어도비 프로그램에서만 열리는 양식이라"));
    }
    if document.page_iter().next().is_none() {
        return Err(AppError::unsupported("읽을 수 있는 쪽이 없습니다"));
    }
    if !is_whole(&document) {
        return Err(because("일부가 손상되어 있어"));
    }
    Ok(document)
}

/// 빠뜨리지 않고 다 읽었는지. 손상된 파일은 읽을 수 있는 데까지만 읽혀서, 그대로 합치면 쪽이나 글이 말없이 사라진다.
fn is_whole(document: &Document) -> bool {
    let is_listed = |id: &ObjectId| {
        let entry = document.reference_table.get(id.0);
        entry.is_some_and(|entry| matches!(entry, XrefEntry::Normal { .. } | XrefEntry::Compressed { .. }))
    };
    let mut seen = HashSet::new();
    let mut next: Vec<ObjectId> = document.trailer.get(b"Root").and_then(Object::as_reference).into_iter().collect();
    while let Some(id) = next.pop() {
        if !seen.insert(id) {
            continue;
        }
        match document.objects.get(&id) {
            // 목록에는 있는데 읽지 못했다. 목록에도 없는 것은 원래 없는 것이다.
            None if is_listed(&id) => return false,
            None => {}
            // 어디까지인지 적혀 있지 않아 내용을 읽지 못했다.
            Some(Object::Stream(stream)) if stream.content.is_empty() && stream.start_position.is_some() => {
                return false
            }
            Some(object) => references(object, &mut next),
        }
    }
    let pages: Vec<&Dictionary> = document.page_iter().filter_map(|page| document.get_dictionary(page).ok()).collect();
    let tree = document.catalog().ok().and_then(|catalog| dict(document, catalog, b"Pages"));
    let count = tree.and_then(|tree| document.dereference(tree.get(b"Count").ok()?).ok()?.1.as_i64().ok());
    // 잠긴 것을 잘못 풀면 알아볼 수 없는 것이 된다.
    let is_open = |page: &&Dictionary| {
        let contents = match page.get(b"Contents") {
            Ok(Object::Array(list)) => list.iter().collect(),
            Ok(one) => vec![one],
            Err(_) => Vec::new(),
        };
        contents.into_iter().filter_map(|one| document.dereference(one).ok()?.1.as_stream().ok()).all(|stream| {
            // 누른 글은 늘 정해진 두 바이트로 시작한다.
            let starts_right =
                matches!(stream.content[..], [a, b, ..] if a & 15 == 8 && (u16::from(a) << 8 | u16::from(b)) % 31 == 0);
            starts_right || !stream.filters().is_ok_and(|filters| filters == [b"FlateDecode"])
        })
    };
    count.is_none_or(|count| count <= pages.len() as i64)
        && (document.encryption_state.is_none() || pages.iter().all(is_open))
}

/// 안에서 가리키는 것 모두
pub(super) fn references(object: &Object, found: &mut Vec<ObjectId>) {
    match object {
        Object::Reference(id) => found.push(*id),
        Object::Array(list) => list.iter().for_each(|one| references(one, found)),
        Object::Dictionary(dict) | Object::Stream(Stream { dict, .. }) => {
            dict.iter().for_each(|(_, one)| references(one, found));
        }
        _ => {}
    }
}

/// 안에 든 것까지 모두 돌아본다.
fn walk(object: &mut Object, look: &mut dyn FnMut(&mut Object)) {
    look(object);
    match object {
        Object::Array(list) => list.iter_mut().for_each(|one| walk(one, look)),
        Object::Dictionary(dict) => dict.iter_mut().for_each(|(_, one)| walk(one, look)),
        Object::Stream(stream) => stream.dict.iter_mut().for_each(|(_, one)| walk(one, look)),
        _ => {}
    }
}

/// 가리키는 것까지 따라가 사전을 얻는다.
pub(super) fn dict<'a>(document: &'a Document, of: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    document.dereference(of.get(key).ok()?).ok()?.1.as_dict().ok()
}

pub(super) fn array<'a>(document: &'a Document, of: &'a Dictionary, key: &[u8]) -> Option<&'a Vec<Object>> {
    document.dereference(of.get(key).ok()?).ok()?.1.as_array().ok()
}

/// 이름 나무에 적힌 이름과 값
fn names(document: &Document, tree: &Dictionary) -> Vec<(Vec<u8>, Object)> {
    let mut found = Vec::new();
    gather(document, tree, 0, &mut HashSet::new(), &mut found);
    found
}

/// `seen`은 이미 본 가지. 자기를 다시 가리키는 나무도 있다.
fn gather(
    document: &Document,
    tree: &Dictionary,
    depth: usize,
    seen: &mut HashSet<ObjectId>,
    found: &mut Vec<(Vec<u8>, Object)>,
) {
    for pair in array(document, tree, b"Names").map(Vec::as_slice).unwrap_or_default().chunks_exact(2) {
        if let Ok((_, Object::String(name, _))) = document.dereference(&pair[0]) {
            found.push((name.clone(), pair[1].clone()));
        }
    }
    if depth < DEEPEST {
        for kid in array(document, tree, b"Kids").map(Vec::as_slice).unwrap_or_default() {
            match document.dereference(kid) {
                Ok((id, Object::Dictionary(kid))) if id.is_none_or(|id| seen.insert(id)) => {
                    gather(document, kid, depth + 1, seen, found);
                }
                _ => {}
            }
        }
    }
}

/// 문서에서 이름을 붙여 둔 자리. 합치면 이름이 겹칠 수 있어, 이름 대신 자리를 바로 적는다.
fn places(document: &Document) -> HashMap<Vec<u8>, Object> {
    let Ok(catalog) = document.catalog() else { return HashMap::new() };
    let mut found = Vec::new();
    if let Some(old) = dict(document, catalog, b"Dests") {
        found.extend(old.iter().map(|(name, place)| (name.clone(), place.clone())));
    }
    if let Some(tree) = dict(document, catalog, b"Names").and_then(|all| dict(document, all, b"Dests")) {
        found.extend(names(document, tree));
    }
    let place = |object: &Object| match document.dereference(object).ok()?.1 {
        Object::Dictionary(dict) => document.dereference(dict.get(b"D").ok()?).ok()?.1.as_array().ok().cloned(),
        Object::Array(list) => Some(list.clone()),
        _ => None,
    };
    found.into_iter().filter_map(|(name, object)| Some((name, Object::Array(place(&object)?)))).collect()
}

/// 이름으로 가리킨 링크와 목차를 자리로 바꾼다.
pub(super) fn name_to_place(document: &mut Document) {
    let places = places(document);
    if places.is_empty() {
        return;
    }
    let mut fix = |object: &mut Object| {
        let Ok(dict) = object.as_dict_mut() else { return };
        let is_jump = dict.get(b"S").and_then(Object::as_name).is_ok_and(|name| name == b"GoTo");
        for key in [&b"Dest"[..], b"D"] {
            if key == b"D" && !is_jump {
                continue;
            }
            let place = match dict.get(key) {
                Ok(Object::Name(name) | Object::String(name, _)) => places.get(name),
                _ => None,
            };
            if let Some(place) = place {
                dict.set(key, place.clone());
            }
        }
    };
    document.objects.values_mut().for_each(|object| walk(object, &mut fix));
}

/// 쪽이 위에서 물려받는 것을 쪽마다 적는다. 다른 자리로 옮겨도 크기와 방향이 그대로다.
pub(super) fn settle(document: &mut Document, pages: &[ObjectId]) {
    for &page in pages {
        let found = INHERITED.map(|key| inherited(document, page, key));
        let Ok(page) = document.get_dictionary_mut(page) else { continue };
        for (key, value) in INHERITED.into_iter().zip(found) {
            match value {
                Some(value) => page.set(key, value),
                None if key == b"MediaBox" => page.set(key, vec![0.into(), 0.into(), 612.into(), 792.into()]),
                None => {}
            }
        }
    }
}

/// 목차의 줄들을 `parent` 아래에 차례대로 잇는다.
pub(super) fn chain(document: &mut Document, lines: &[ObjectId], parent: ObjectId) {
    for (at, id) in lines.iter().enumerate() {
        let Ok(line) = document.get_dictionary_mut(*id) else { continue };
        line.set("Parent", parent);
        for (key, beside) in [("Prev", at.checked_sub(1)), ("Next", Some(at + 1))] {
            match beside.and_then(|at| lines.get(at)) {
                Some(beside) => line.set(key, *beside),
                None => drop(line.remove(key.as_bytes())),
            }
        }
    }
}

/// 이어 붙이는 중인 문서
pub(super) struct Merged {
    document: Document,
    root: ObjectId,
    /// 파일마다 하나씩인 쪽 묶음
    parts: Vec<Object>,
    pages: usize,
    /// 목차와 그 맨 윗줄. 이름을 준 파일마다 한 줄씩이다
    outlines: ObjectId,
    chapters: Vec<ObjectId>,
    fields: Vec<Object>,
    field_names: BTreeSet<Vec<u8>>,
    /// 양식에 함께 적힌 것. 글꼴과 기본 모양
    form: Dictionary,
    attached: Vec<(Vec<u8>, Object)>,
    layers: Layers,
}

/// 켜고 끄는 층
#[derive(Default)]
struct Layers {
    all: Vec<Object>,
    off: Vec<Object>,
    order: Vec<Object>,
    groups: Vec<Object>,
    locked: Vec<Object>,
}

impl Merged {
    pub(super) fn new() -> Self {
        let mut document = Document::with_version("1.5");
        let (root, outlines) = (document.new_object_id(), document.new_object_id());
        Self {
            document,
            root,
            parts: Vec::new(),
            pages: 0,
            outlines,
            chapters: Vec::new(),
            fields: Vec::new(),
            field_names: BTreeSet::new(),
            form: Dictionary::new(),
            attached: Vec::new(),
            layers: Layers::default(),
        }
    }

    /// 모아 둔 사진으로 한 쪽을 만든다.
    fn add_sheet(&mut self, sheet: &mut Vec<(Photo, String)>, per: usize, has_titles: bool) {
        if sheet.is_empty() {
            return;
        }
        let (photos, mut names): (Vec<_>, Vec<_>) = std::mem::take(sheet).into_iter().unzip();
        names.dedup();
        self.add(photos::page(photos, per), has_titles.then(|| names.join(", ")));
    }

    /// 문서를 뒤에 잇는다. `title`을 주면 목차에 그 줄을 더하고, 문서의 목차를 그 아래에 둔다.
    pub(super) fn add(&mut self, mut document: Document, title: Option<String>) {
        name_to_place(&mut document);
        let pages: Vec<ObjectId> = document.page_iter().collect();
        settle(&mut document, &pages);
        for &page in &pages {
            if let Ok(page) = document.get_dictionary_mut(page) {
                page.remove(b"StructParents");
            }
        }
        let ids = self.take_in(&mut document);
        let pages: Vec<ObjectId> = pages.iter().filter_map(|page| ids.get(page).copied()).collect();
        let Some(&first) = pages.first() else { return };
        let part = self.document.new_object_id();
        for page in &pages {
            if let Ok(page) = self.document.get_dictionary_mut(*page) {
                page.set("Parent", part);
            }
        }
        let count = pages.len();
        self.document.objects.insert(
            part,
            dictionary! {
                "Type" => "Pages", "Parent" => self.root, "Count" => count as i64,
                "Kids" => pages.into_iter().map(Object::Reference).collect::<Vec<_>>(),
            }
            .into(),
        );
        self.parts.push(part.into());
        self.pages += count;

        let old = document.trailer.get(b"Root").and_then(Object::as_reference).ok().and_then(|id| ids.get(&id));
        let catalog = old.and_then(|id| self.document.get_dictionary(*id).ok()).cloned().unwrap_or_default();
        self.add_chapter(&catalog, title, first);
        self.add_form(&catalog);
        self.add_files(&catalog);
        self.add_layers(&catalog);
    }

    /// 문서에 든 것을 모두 새 번호로 옮긴다. 옛 번호와 새 번호를 돌려준다.
    fn take_in(&mut self, document: &mut Document) -> HashMap<ObjectId, ObjectId> {
        let objects = std::mem::take(&mut document.objects);
        let start = self.document.max_id + 1;
        let ids: HashMap<ObjectId, ObjectId> =
            objects.keys().zip(start..).map(|(id, number)| (*id, (number, 0))).collect();
        self.document.max_id += objects.len() as u32;
        let mut renumber = |object: &mut Object| {
            if let Object::Reference(id) = object {
                // 없는 것을 가리키면 비워 둔다. 그대로 두면 다른 문서의 것을 가리키게 된다.
                *object = ids.get(id).map_or(Object::Null, |id| Object::Reference(*id));
            }
        };
        for (id, mut object) in objects {
            walk(&mut object, &mut renumber);
            self.document.objects.insert(ids[&id], object);
        }
        if document.version > self.document.version {
            self.document.version.clone_from(&document.version);
        }
        ids
    }

    /// 목차를 잇는다.
    fn add_chapter(&mut self, catalog: &Dictionary, title: Option<String>, first: ObjectId) {
        let tops =
            dict(&self.document, catalog, b"Outlines").map(|root| lines(&self.document, root)).unwrap_or_default();
        let Some(title) = title else {
            self.chapters.extend(tops);
            return;
        };
        let chapter = self.document.new_object_id();
        let mut line = dictionary! { "Title" => text_string(&title), "Dest" => vec![first.into(), "Fit".into()] };
        if let (Some(&from), Some(&to)) = (tops.first(), tops.last()) {
            line.set("First", from);
            line.set("Last", to);
            // 접어 둔다. 음수는 펼치면 보일 줄의 수다.
            line.set("Count", -(tops.len() as i64));
            chain(&mut self.document, &tops, chapter);
        }
        self.document.objects.insert(chapter, line.into());
        self.chapters.push(chapter);
    }

    /// 적어 넣은 양식을 잇는다. 칸의 이름이 같으면 한쪽에 적은 것이 다른 쪽에도 나오므로 이름을 바꾼다.
    fn add_form(&mut self, catalog: &Dictionary) {
        let Some(form) = dict(&self.document, catalog, b"AcroForm").cloned() else { return };
        let fields = array(&self.document, &form, b"Fields").cloned().unwrap_or_default();
        for field in fields {
            let Ok(id) = field.as_reference() else { continue };
            let Ok(dict) = self.document.get_dictionary(id) else { continue };
            // 서명은 문서 전체를 확인하는 것이라 합치면 맞지 않게 된다. 도장의 모양은 쪽에 남는다.
            if dict.get(b"FT").and_then(Object::as_name).is_ok_and(|kind| kind == b"Sig") {
                self.unsign(id);
                continue;
            }
            let name = dict.get(b"T").and_then(Object::as_str).map(<[u8]>::to_vec).unwrap_or_default();
            let mut free = name.clone();
            let mut number = 2;
            while !self.field_names.insert(free.clone()) {
                free = numbered(&name, number);
                number += 1;
            }
            if free != name {
                if let Ok(dict) = self.document.get_dictionary_mut(id) {
                    dict.set("T", Object::string_literal(free));
                }
            }
            self.fields.push(field);
            self.unsign(id);
        }
        // 글꼴과 기본 모양은 앞의 문서 것을 두고, 거기에 없는 것만 더한다.
        for key in [&b"DA"[..], b"Q", b"NeedAppearances"] {
            if let (false, Ok(value)) = (self.form.has(key), form.get(key)) {
                self.form.set(key, value.clone());
            }
        }
        let Some(theirs) = dict(&self.document, &form, b"DR").cloned() else { return };
        let mut shared = self.form.get(b"DR").and_then(Object::as_dict).cloned().unwrap_or_default();
        for (kind, _) in theirs.iter() {
            let Some(more) = dict(&self.document, &theirs, kind).cloned() else { continue };
            let mut list = shared.get(kind).and_then(Object::as_dict).cloned().unwrap_or_default();
            for (name, value) in more.iter().filter(|(name, _)| !list.has(name)).collect::<Vec<_>>() {
                list.set(name.clone(), value.clone());
            }
            shared.set(kind.clone(), list);
        }
        self.form.set("DR", shared);
    }

    /// 이 칸과 그 아래에 묶인 칸에서 서명을 지운다.
    fn unsign(&mut self, top: ObjectId) {
        let (mut seen, mut next) = (HashSet::new(), vec![top]);
        while let Some(id) = next.pop() {
            let Some(dict) = self.document.get_dictionary(id).ok().filter(|_| seen.insert(id)) else { continue };
            let kids = array(&self.document, dict, b"Kids").into_iter().flatten();
            next.extend(kids.filter_map(|kid| kid.as_reference().ok()));
            let is_sign = dict.get(b"FT").and_then(Object::as_name).is_ok_and(|kind| kind == b"Sig");
            if let (true, Ok(dict)) = (is_sign, self.document.get_dictionary_mut(id)) {
                dict.remove(b"V");
            }
        }
    }

    /// 문서에 첨부한 파일
    fn add_files(&mut self, catalog: &Dictionary) {
        let tree = dict(&self.document, catalog, b"Names").and_then(|all| dict(&self.document, all, b"EmbeddedFiles"));
        let found = tree.map(|tree| names(&self.document, tree)).unwrap_or_default();
        // 이름 나무는 이름의 차례대로 적어야 한다. 앞에 번호를 붙여 문서끼리 겹치지 않게 한다.
        let part = self.parts.len();
        self.attached.extend(found.into_iter().map(|(name, file)| {
            let mut key = format!("{part:05} ").into_bytes();
            key.extend(name);
            (key, file)
        }));
    }

    fn add_layers(&mut self, catalog: &Dictionary) {
        let Some(all) = dict(&self.document, catalog, b"OCProperties") else { return };
        let groups = array(&self.document, all, b"OCGs").cloned().unwrap_or_default();
        let Some(now) = dict(&self.document, all, b"D") else {
            self.layers.all.extend(groups);
            return;
        };
        let list = |key: &[u8]| array(&self.document, now, key).cloned().unwrap_or_default();
        let is_off = now.get(b"BaseState").and_then(Object::as_name).is_ok_and(|state| state == b"OFF");
        let off = if is_off {
            let on = list(b"ON");
            groups.iter().filter(|group| !on.contains(group)).cloned().collect()
        } else {
            list(b"OFF")
        };
        let (order, radio, locked) = (list(b"Order"), list(b"RBGroups"), list(b"Locked"));
        self.layers.all.extend(groups);
        self.layers.off.extend(off);
        self.layers.order.extend(order);
        self.layers.groups.extend(radio);
        self.layers.locked.extend(locked);
    }

    /// `to`에 적고, 적은 것을 다시 읽어 빠진 쪽이 없는지 본다.
    pub(super) fn write(self, to: &Path) -> Result<()> {
        let pages = self.pages;
        let mut document = self.finish();
        let mut out = BufWriter::new(File::create(to)?);
        document.save_modern(&mut out)?;
        out.flush()?;
        out.get_ref().sync_all()?;
        drop(document);
        let made = Document::load_with_options(to, LoadOptions::with_filter(only_pages));
        if !made.is_ok_and(|made| made.page_iter().count() == pages) {
            return Err(AppError::other("만든 문서가 온전하지 않아 남기지 않았습니다"));
        }
        Ok(())
    }

    fn finish(self) -> Document {
        let Self { mut document, root, parts, pages, outlines, chapters, fields, form, mut attached, layers, .. } =
            self;
        document
            .objects
            .insert(root, dictionary! { "Type" => "Pages", "Kids" => parts, "Count" => pages as i64 }.into());
        chain(&mut document, &chapters, outlines);
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => root };
        if let (Some(&first), Some(&last)) = (chapters.first(), chapters.last()) {
            document.objects.insert(
                outlines,
                dictionary! { "Type" => "Outlines", "First" => first, "Last" => last, "Count" => chapters.len() as i64 }.into(),
            );
            catalog.set("Outlines", outlines);
        }
        if !fields.is_empty() {
            let mut form = form;
            form.set("Fields", fields);
            catalog.set("AcroForm", document.add_object(form));
        }
        if !attached.is_empty() {
            attached.sort_by(|(a, _), (b, _)| a.cmp(b));
            let list: Vec<Object> =
                attached.into_iter().flat_map(|(name, file)| [Object::string_literal(name), file]).collect();
            let tree = document.add_object(dictionary! { "Names" => list });
            catalog.set("Names", dictionary! { "EmbeddedFiles" => tree });
        }
        if !layers.all.is_empty() {
            let mut now = dictionary! { "Order" => layers.order, "OFF" => layers.off };
            for (key, list) in [("RBGroups", layers.groups), ("Locked", layers.locked)] {
                if !list.is_empty() {
                    now.set(key, list);
                }
            }
            catalog.set("OCProperties", dictionary! { "OCGs" => layers.all, "D" => now });
        }
        let catalog = document.add_object(catalog);
        document.trailer.set("Root", catalog);
        // 옛 목록처럼 이제 아무도 가리키지 않는 것은 빼고 적는다.
        document.prune_objects();
        document
    }
}

/// 읽으면서 쪽의 목록만 남긴다. 쪽에 놓인 것까지 들고 있으면 파일 크기의 두 배만큼 메모리를 쓴다.
fn only_pages(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    // 목록도 묶어서 눌러 둔 것 안에 들어 있다.
    let is_content = object.as_stream().is_ok_and(|stream| !stream.dict.has_type(b"ObjStm"));
    (!is_content).then(|| (id, object.clone()))
}

/// `이름 (2)`. 두 바이트로 적은 이름이면 붙이는 글자도 두 바이트로 적는다.
fn numbered(name: &[u8], number: usize) -> Vec<u8> {
    let more = format!(" ({number})");
    let mut made = name.to_vec();
    if name.starts_with(&[0xFE, 0xFF]) {
        made.extend(more.encode_utf16().flat_map(u16::to_be_bytes));
    } else {
        made.extend(more.into_bytes());
    }
    made
}

/// 쪽에 적혀 있지 않으면 그 위에서 찾는다.
fn inherited(document: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut now = document.get_dictionary(page).ok()?;
    for _ in 0..DEEPEST {
        if let Ok(value) = now.get(key) {
            if !matches!(document.dereference(value), Ok((_, Object::Null)) | Err(_)) {
                return Some(value.clone());
            }
        }
        now = dict(document, now, b"Parent")?;
    }
    None
}

/// `root` 바로 아래에 있는 목차의 줄들
pub(super) fn lines(document: &Document, root: &Dictionary) -> Vec<ObjectId> {
    let mut found = BTreeMap::new();
    let mut next = root.get(b"First").and_then(Object::as_reference).ok();
    while let Some(id) = next {
        let Ok(line) = document.get_dictionary(id) else { break };
        // 제 뒤를 다시 가리키는 잘못된 파일에서 끝없이 돌지 않게 한다.
        let turn = found.len();
        if found.contains_key(&id) {
            break;
        }
        found.insert(id, turn);
        next = line.get(b"Next").and_then(Object::as_reference).ok();
    }
    let mut list: Vec<(usize, ObjectId)> = found.into_iter().map(|(id, turn)| (turn, id)).collect();
    list.sort_unstable();
    list.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::convert::picture::tests::sample;
    use lopdf::{EncryptionState, EncryptionVersion};

    /// 쪽마다 제 글을 적은 문서. 크기와 돌린 방향은 쪽이 아니라 위에 적는다.
    pub struct Book {
        pub document: Document,
        pub pages: Vec<ObjectId>,
        root: ObjectId,
    }

    pub fn book(texts: &[&str]) -> Book {
        let mut document = Document::with_version("1.4");
        let tree = document.new_object_id();
        let font =
            document.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
        let pages: Vec<ObjectId> = texts
            .iter()
            .map(|text| {
                let content =
                    Stream::new(dictionary! {}, format!("BT /F1 12 Tf 50 700 Td ({text}) Tj ET").into_bytes());
                let content = document.add_object(content);
                document.add_object(dictionary! { "Type" => "Page", "Parent" => tree, "Contents" => content })
            })
            .collect();
        document.objects.insert(
            tree,
            dictionary! {
                "Type" => "Pages", "Count" => pages.len() as i64, "Rotate" => 90,
                "Kids" => pages.iter().map(|page| (*page).into()).collect::<Vec<Object>>(),
                "MediaBox" => vec![0.into(), 0.into(), 300.into(), 400.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            }
            .into(),
        );
        let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        document.trailer.set("Root", root);
        Book { document, pages, root }
    }

    /// 쪽마다 글을 적은 PDF를 `path`에 만든다.
    pub fn write_book(path: &Path, texts: &[&str]) {
        book(texts).document.save(path).unwrap();
    }

    /// 쪽마다 적힌 글
    pub fn read_book(path: &Path) -> Vec<String> {
        let made = Document::load(path).unwrap();
        (1..=made.page_iter().count() as u32).map(|page| text(&made, page)).collect()
    }

    impl Book {
        pub fn root(&self) -> ObjectId {
            self.root
        }

        pub fn catalog(&mut self) -> &mut Dictionary {
            self.document.get_dictionary_mut(self.root).unwrap()
        }

        pub fn save(&mut self, dir: &Path, name: &str) -> PathBuf {
            let path = dir.join(name);
            self.document.save(&path).unwrap();
            path
        }
    }

    fn join(dir: &Path, files: &[PathBuf]) -> (Document, Vec<(PathBuf, AppError)>) {
        join_with(dir, files, &[], 1)
    }

    fn join_with(dir: &Path, files: &[PathBuf], turns: &[u8], per: usize) -> (Document, Vec<(PathBuf, AppError)>) {
        let to = dir.join("합침");
        let failed = merge(files, turns, per, &to, &mut |_, _| true).unwrap();
        (if failed.is_empty() { Document::load(&to).unwrap() } else { Document::new() }, failed)
    }

    pub fn text(document: &Document, page: u32) -> String {
        document.extract_text(&[page]).unwrap().trim().to_string()
    }

    pub fn title(line: &Dictionary) -> String {
        lopdf::decode_text_string(line.get(b"Title").unwrap()).unwrap()
    }

    #[test]
    fn pages_come_in_order_with_their_size_and_turn() {
        let tmp = tempfile::tempdir().unwrap();
        let mut second = book(&["three"]);
        let page = second.pages[0];
        let page = second.document.get_dictionary_mut(page).unwrap();
        page.set("MediaBox", vec![0.into(), 0.into(), 100.into(), 100.into()]);
        page.set("Rotate", 0);
        let files = [book(&["one", "two"]).save(tmp.path(), "가.pdf"), second.save(tmp.path(), "나.pdf")];
        let before: Vec<_> = files.iter().map(|path| std::fs::read(path).unwrap()).collect();
        let (made, failed) = join(tmp.path(), &files);
        assert!(failed.is_empty());
        assert_eq!([1, 2, 3].map(|page| text(&made, page)), ["one", "two", "three"]);
        let page = |at: usize| made.get_dictionary(made.page_iter().nth(at).unwrap()).unwrap();
        let shape = |at: usize| {
            let size = page(at).get(b"MediaBox").unwrap().as_array().unwrap();
            (size[2].as_i64().unwrap(), page(at).get(b"Rotate").unwrap().as_i64().unwrap())
        };
        assert_eq!([0, 1, 2].map(shape), [(300, 90), (300, 90), (100, 0)]);
        let after: Vec<_> = files.iter().map(|path| std::fs::read(path).unwrap()).collect();
        assert!(before == after, "원본은 그대로다");
    }

    #[test]
    fn every_file_is_a_chapter_and_old_chapters_go_under_it() {
        let tmp = tempfile::tempdir().unwrap();
        let mut first = book(&["one", "two"]);
        let (root, a, b) =
            (first.document.new_object_id(), first.document.new_object_id(), first.document.new_object_id());
        let page = first.pages[1];
        // 하나는 자리를 바로 적고, 하나는 이름으로 적었다.
        let lines = [
            (root, dictionary! { "Type" => "Outlines", "First" => a, "Last" => b, "Count" => 2 }),
            (
                a,
                dictionary! { "Title" => text_string("첫째"), "Parent" => root, "Next" => b, "Dest" => vec![page.into(), "Fit".into()] },
            ),
            (
                b,
                dictionary! { "Title" => text_string("둘째"), "Parent" => root, "Prev" => a, "Dest" => Object::string_literal("place") },
            ),
        ];
        lines.into_iter().for_each(|(id, line)| drop(first.document.objects.insert(id, line.into())));
        first.catalog().set("Outlines", root);
        let place = dictionary! { "D" => vec![page.into(), "XYZ".into(), 0.into(), 100.into(), 0.into()] };
        let names = dictionary! { "Names" => vec![Object::string_literal("place"), place.into()] };
        first.catalog().set("Names", dictionary! { "Dests" => names });
        let files = [first.save(tmp.path(), "계약서.pdf"), book(&["three"]).save(tmp.path(), "별첨 1.pdf")];
        let (made, _) = join(tmp.path(), &files);

        let pages: Vec<ObjectId> = made.page_iter().collect();
        let catalog = made.catalog().unwrap();
        let chapters = lines_of(&made, dict(&made, catalog, b"Outlines").unwrap());
        assert_eq!(chapters.iter().map(|line| title(line)).collect::<Vec<_>>(), ["계약서", "별첨 1"]);
        let to = |line: &Dictionary| line.get(b"Dest").unwrap().as_array().unwrap()[0].as_reference().unwrap();
        assert_eq!((to(chapters[0]), to(chapters[1])), (pages[0], pages[2]));
        let inside = lines_of(&made, chapters[0]);
        assert_eq!(inside.iter().map(|line| title(line)).collect::<Vec<_>>(), ["첫째", "둘째"]);
        assert_eq!((to(inside[0]), to(inside[1])), (pages[1], pages[1]));
        assert!(lines_of(&made, chapters[1]).is_empty());
    }

    pub fn lines_of<'a>(document: &'a Document, root: &Dictionary) -> Vec<&'a Dictionary> {
        lines(document, root).into_iter().map(|id| document.get_dictionary(id).unwrap()).collect()
    }

    #[test]
    fn links_still_lead_to_their_own_page() {
        let tmp = tempfile::tempdir().unwrap();
        let linked = |word: &str| {
            let mut book = book(&[word, "end"]);
            // 두 문서가 같은 이름을 다른 자리에 붙여 두었다.
            let last = book.pages[1];
            book.catalog().set("Dests", dictionary! { "end" => vec![last.into(), "Fit".into()] });
            let jump = dictionary! { "S" => "GoTo", "D" => "end" };
            let link = book.document.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "A" => jump });
            let first = book.pages[0];
            book.document.get_dictionary_mut(first).unwrap().set("Annots", vec![link.into()]);
            book
        };
        let files = [linked("one").save(tmp.path(), "가.pdf"), linked("two").save(tmp.path(), "나.pdf")];
        let (made, _) = join(tmp.path(), &files);
        let pages: Vec<ObjectId> = made.page_iter().collect();
        for (from, to) in [(0, 1), (2, 3)] {
            let page = made.get_dictionary(pages[from]).unwrap();
            let link = array(&made, page, b"Annots").unwrap()[0].as_reference().unwrap();
            let jump = dict(&made, made.get_dictionary(link).unwrap(), b"A").unwrap();
            assert_eq!(jump.get(b"D").unwrap().as_array().unwrap()[0].as_reference().unwrap(), pages[to]);
        }
    }

    #[test]
    fn signatures_inside_a_group_of_fields_are_removed_too() {
        let tmp = tempfile::tempdir().unwrap();
        let mut signed = book(&["form"]);
        let page = signed.pages[0];
        let group = signed.document.new_object_id();
        let mut field = |name: &str, kind: &str, value: Object| {
            signed.document.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => kind,
            "T" => Object::string_literal(name), "V" => value, "P" => page, "Parent" => group })
        };
        let kids = [
            field("name", "Tx", Object::string_literal("Kim")),
            field("sign", "Sig", dictionary! { "Type" => "Sig" }.into()),
        ];
        // 자기를 다시 가리켜도 끝난다.
        let all = [kids[0], kids[1], group].map(Object::from).to_vec();
        signed
            .document
            .objects
            .insert(group, dictionary! { "T" => Object::string_literal("group"), "Kids" => all }.into());
        signed.document.get_dictionary_mut(page).unwrap().set("Annots", kids.map(Object::from).to_vec());
        signed.catalog().set("AcroForm", dictionary! { "Fields" => vec![group.into()] });
        let (made, _) =
            join(tmp.path(), &[signed.save(tmp.path(), "가.pdf"), book(&["two"]).save(tmp.path(), "나.pdf")]);
        let form = dict(&made, made.catalog().unwrap(), b"AcroForm").unwrap();
        let group = made.dereference(&array(&made, form, b"Fields").unwrap()[0]).unwrap().1.as_dict().unwrap();
        let has_value = |at: usize| {
            made.dereference(&array(&made, group, b"Kids").unwrap()[at]).unwrap().1.as_dict().unwrap().has(b"V")
        };
        assert_eq!([0, 1].map(has_value), [true, false]);
    }

    /// 가지마다 자기를 두 번씩 다시 가리키면, 그대로 따라가서는 끝나지 않는다.
    #[test]
    fn names_that_point_back_to_themselves_end() {
        let tmp = tempfile::tempdir().unwrap();
        let mut first = book(&["one"]);
        let page = first.pages[0];
        let (tree, leaf) = (first.document.new_object_id(), first.document.new_object_id());
        let place = vec![page.into(), "Fit".into()];
        first
            .document
            .objects
            .insert(leaf, dictionary! { "Names" => vec![Object::string_literal("place"), place.into()] }.into());
        first
            .document
            .objects
            .insert(tree, dictionary! { "Kids" => vec![tree.into(), tree.into(), leaf.into()] }.into());
        first.catalog().set("Names", dictionary! { "Dests" => tree });
        let (made, failed) =
            join(tmp.path(), &[first.save(tmp.path(), "가.pdf"), book(&["two"]).save(tmp.path(), "나.pdf")]);
        assert!(failed.is_empty());
        assert_eq!([1, 2].map(|page| text(&made, page)), ["one", "two"]);
        assert_eq!(places(&first.document).len(), 1);
    }

    #[test]
    fn filled_in_forms_and_attached_files_are_kept_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let filled = |value: &str| {
            let mut book = book(&["form"]);
            let page = book.pages[0];
            let field = |book: &mut Book, kind: &str, value: Object| {
                book.document.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Widget", "FT" => kind,
                "T" => Object::string_literal("name"), "V" => value, "P" => page })
            };
            let name = field(&mut book, "Tx", Object::string_literal(value));
            let sign = field(&mut book, "Sig", dictionary! { "Type" => "Sig" }.into());
            book.document.get_dictionary_mut(page).unwrap().set("Annots", vec![name.into(), sign.into()]);
            let fonts = dictionary! { "Font" => dictionary! { value => dictionary! { "Type" => "Font" } } };
            let form = dictionary! { "Fields" => vec![name.into(), sign.into()], "DA" => Object::string_literal("/F 0 Tf"), "DR" => fonts };
            book.catalog().set("AcroForm", form);
            let file =
                book.document.add_object(dictionary! { "Type" => "Filespec", "F" => Object::string_literal(value) });
            let files = dictionary! { "Names" => vec![Object::string_literal("a"), file.into()] };
            book.catalog().set("Names", dictionary! { "EmbeddedFiles" => files });
            book
        };
        let files = [filled("Kim").save(tmp.path(), "가.pdf"), filled("Lee").save(tmp.path(), "나.pdf")];
        let (made, _) = join(tmp.path(), &files);
        let catalog = made.catalog().unwrap();
        let form = dict(&made, catalog, b"AcroForm").unwrap();
        let fields: Vec<(&[u8], &[u8])> = array(&made, form, b"Fields")
            .unwrap()
            .iter()
            .map(|field| made.get_dictionary(field.as_reference().unwrap()).unwrap())
            .map(|field| (field.get(b"T").unwrap().as_str().unwrap(), field.get(b"V").unwrap().as_str().unwrap()))
            .collect();
        assert_eq!(fields, [(&b"name"[..], &b"Kim"[..]), (b"name (2)", b"Lee")]);
        let fonts = dict(&made, dict(&made, form, b"DR").unwrap(), b"Font").unwrap();
        assert!(fonts.has(b"Kim") && fonts.has(b"Lee"));
        let attached = names(&made, dict(&made, dict(&made, catalog, b"Names").unwrap(), b"EmbeddedFiles").unwrap());
        let names: Vec<&[u8]> = attached
            .iter()
            .map(|(_, file)| {
                made.get_dictionary(file.as_reference().unwrap()).unwrap().get(b"F").unwrap().as_str().unwrap()
            })
            .collect();
        assert_eq!(names, [b"Kim", b"Lee"]);
        // 서명은 합치면 맞지 않게 되므로, 확인됐다고 나오지 않게 뺀다.
        let is_signed = |object: &Object| {
            object.as_dict().is_ok_and(|dict| {
                dict.get(b"FT").and_then(Object::as_name).is_ok_and(|kind| kind == b"Sig") && dict.has(b"V")
            })
        };
        assert!(!made.objects.values().any(is_signed));
    }

    #[test]
    fn layers_keep_what_was_hidden() {
        let tmp = tempfile::tempdir().unwrap();
        let mut first = book(&["one"]);
        let [shown, hidden] = ["shown", "hidden"].map(|name| {
            first.document.add_object(dictionary! { "Type" => "OCG", "Name" => Object::string_literal(name) })
        });
        let now = dictionary! { "Order" => vec![shown.into(), hidden.into()], "OFF" => vec![hidden.into()] };
        first.catalog().set("OCProperties", dictionary! { "OCGs" => vec![shown.into(), hidden.into()], "D" => now });
        let files = [book(&["zero"]).save(tmp.path(), "가.pdf"), first.save(tmp.path(), "나.pdf")];
        let (made, _) = join(tmp.path(), &files);
        let layers = dict(&made, made.catalog().unwrap(), b"OCProperties").unwrap();
        assert_eq!(array(&made, layers, b"OCGs").unwrap().len(), 2);
        let off = array(&made, dict(&made, layers, b"D").unwrap(), b"OFF").unwrap();
        let name = made.get_dictionary(off[0].as_reference().unwrap()).unwrap().get(b"Name").unwrap();
        assert_eq!((off.len(), name.as_str().unwrap()), (1, &b"hidden"[..]));
    }

    pub fn lock(book: &mut Book, user: &str, permissions: Permissions) {
        book.document
            .trailer
            .set("ID", vec![Object::string_literal("1234567890123456"), Object::string_literal("1234567890123456")]);
        let version = EncryptionVersion::V2 {
            document: &book.document,
            owner_password: "owner",
            user_password: user,
            key_length: 128,
            permissions,
        };
        let state = EncryptionState::try_from(version).unwrap();
        book.document.encrypt(&state).unwrap();
    }

    #[test]
    fn what_cannot_be_joined_is_named_and_nothing_is_made() {
        let tmp = tempfile::tempdir().unwrap();
        let good = book(&["one"]).save(tmp.path(), "가.pdf");
        let mut closed = book(&["two"]);
        lock(&mut closed, "1234", Permissions::all());
        let mut kept = book(&["three"]);
        lock(&mut kept, "", Permissions::PRINTABLE);
        let fake = tmp.path().join("가짜.pdf");
        std::fs::write(&fake, b"%PDF-1.4 nothing").unwrap();
        let files = [
            closed.save(tmp.path(), "암호.pdf"),
            good.clone(),
            kept.save(tmp.path(), "막음.pdf"),
            fake,
            tmp.path().join("없음.pdf"),
        ];
        let (_, failed) = join(tmp.path(), &files);
        let failed: Vec<(String, ErrorCode)> =
            failed.iter().map(|(path, error)| (paths::file_name(path), error.code)).collect();
        let expected = [
            ("암호.pdf", ErrorCode::Unsupported),
            ("막음.pdf", ErrorCode::Unsupported),
            ("가짜.pdf", ErrorCode::Unsupported),
            ("없음.pdf", ErrorCode::NotFound),
        ];
        assert_eq!(failed, expected.map(|(name, code)| (name.to_string(), code)));
        assert!(!tmp.path().join("합침").exists());

        // 열 때 암호를 묻지 않고 고치는 것도 막지 않았으면 합친다. 만든 것에는 암호가 없다.
        let mut open = book(&["four"]);
        lock(&mut open, "", Permissions::all());
        let (made, failed) = join(tmp.path(), &[good, open.save(tmp.path(), "열림.pdf")]);
        assert!(failed.is_empty() && !made.is_encrypted());
        assert_eq!([1, 2].map(|page| text(&made, page)), ["one", "four"]);
    }

    #[test]
    fn what_is_too_big_to_hold_is_refused_before_reading() {
        let tmp = tempfile::tempdir().unwrap();
        let small = book(&["one"]).save(tmp.path(), "가.pdf");
        let huge = tmp.path().join("나.pdf");
        File::create(&huge).unwrap().set_len(MOST).unwrap();
        let to = tmp.path().join("합침");
        let error = merge(&[small, huge.clone()], &[], 1, &to, &mut |_, _| true).unwrap_err();
        assert_eq!(error.message, "만들 PDF가 2GB를 넘습니다. 나누어 만들어 주세요");
        assert!(!to.exists());
        File::options().write(true).open(&huge).unwrap().set_len(MOST + 1).unwrap();
        assert_eq!(open(&huge, "합칠 수 없습니다").unwrap_err().message, "2GB가 넘어 합칠 수 없습니다");
    }

    #[test]
    fn checking_what_was_made_holds_only_its_pages() {
        let tmp = tempfile::tempdir().unwrap();
        let files = ["가.pdf", "나.pdf"].map(|name| book(&["one", "two"]).save(tmp.path(), name));
        assert_eq!(join(tmp.path(), &files).1.len(), 0);
        let made = tmp.path().join("합침");
        let picked = Document::load_with_options(made, LoadOptions::with_filter(only_pages)).unwrap();
        assert_eq!(picked.page_iter().count(), 4);
        let mut held = picked.objects.values().filter_map(|object| object.as_stream().ok());
        assert!(held.all(|stream| stream.dict.has_type(b"ObjStm")));
    }

    #[test]
    fn a_half_readable_file_is_not_joined() {
        let tmp = tempfile::tempdir().unwrap();
        let path = book(&["one", "two"]).save(tmp.path(), "가.pdf");
        let whole = std::fs::read(&path).unwrap();
        let broken = |from: &str, to: &str| {
            let at = whole.windows(from.len()).position(|part| part == from.as_bytes()).unwrap();
            let bytes = [&whole[..at], to.as_bytes(), &whole[at + from.len()..]].concat();
            std::fs::write(&path, bytes).unwrap();
            join(tmp.path(), std::slice::from_ref(&path)).1.pop().map(|(_, error)| error.code)
        };
        // 쪽 하나를 읽을 수 없다. 내용의 길이가 적혀 있지 않다. 적힌 것보다 쪽이 모자라다.
        assert_eq!(broken("/Type/Page/", ")Type/Page/"), Some(ErrorCode::Unsupported));
        assert_eq!(broken("/Length", "/Lengte"), Some(ErrorCode::Unsupported));
        assert_eq!(broken("/Count 2", "/Count 3"), Some(ErrorCode::Unsupported));
        assert_eq!(broken("/Count 2", "/Count 2"), None);
    }

    /// 사진을 쪽마다 몇 장 놓았는지. PDF에서 온 쪽은 0이다
    fn photos_on(document: &Document) -> Vec<usize> {
        let on = |page| {
            let list = dict(document, document.get_dictionary(page).unwrap(), b"Resources").unwrap();
            dict(document, list, b"XObject").map_or(0, Dictionary::len)
        };
        document.page_iter().map(on).collect()
    }

    #[test]
    fn photos_and_documents_go_in_one_file_in_the_given_order() {
        let tmp = tempfile::tempdir().unwrap();
        let photo = |name: &str| {
            let path = tmp.path().join(name);
            std::fs::write(&path, sample(80, 40)).unwrap();
            path
        };
        let files = [
            photo("앞면.png"),
            photo("뒷면.png"),
            photo("통장.png"),
            book(&["one", "two"]).save(tmp.path(), "신청서.PDF"),
            photo("도장.png"),
        ];
        let titles = |made: &Document| -> Vec<String> {
            let root = dict(made, made.catalog().unwrap(), b"Outlines");
            root.map(|root| lines_of(made, root).into_iter().map(title).collect()).unwrap_or_default()
        };
        // PDF를 만나면 덜 찬 쪽도 거기에서 끝난다.
        let (made, failed) = join_with(tmp.path(), &files, &[], 2);
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(photos_on(&made), [2, 1, 0, 0, 1]);
        assert_eq!(titles(&made), ["앞면, 뒷면", "통장", "신청서", "도장"]);
        let (made, _) = join(tmp.path(), &files);
        assert_eq!(photos_on(&made), [1, 1, 1, 0, 0, 1]);
        // 사진뿐이면 이름만 늘어선 목차를 만들지 않는다.
        let (made, _) = join_with(tmp.path(), &files[..3], &[0, 1], 4);
        assert_eq!((photos_on(&made), titles(&made)), (vec![3], Vec::new()));
    }

    #[test]
    fn a_photo_that_cannot_be_read_is_named_and_nothing_is_made() {
        let tmp = tempfile::tempdir().unwrap();
        let (good, fake) = (tmp.path().join("사진.png"), tmp.path().join("가짜.png"));
        std::fs::write(&good, sample(8, 8)).unwrap();
        std::fs::write(&fake, b"not a picture").unwrap();
        let files = [good.clone(), fake, good, tmp.path().join("없음.png"), tmp.path().join("없음.pdf")];
        let (_, failed) = join_with(tmp.path(), &files, &[], 2);
        let failed: Vec<_> = failed.iter().map(|(path, error)| (paths::file_name(path), error.code)).collect();
        let expected = [
            ("가짜.png", ErrorCode::Unsupported),
            ("없음.png", ErrorCode::NotFound),
            ("없음.pdf", ErrorCode::NotFound),
        ];
        assert_eq!(failed, expected.map(|(name, code)| (name.to_string(), code)));
        assert!(!tmp.path().join("합침").exists());
    }

    #[test]
    fn stops_when_told() {
        let tmp = tempfile::tempdir().unwrap();
        let files = [book(&["one"]).save(tmp.path(), "가.pdf"), book(&["two"]).save(tmp.path(), "나.pdf")];
        let to = tmp.path().join("합침");
        let stopped = merge(&files, &[], 1, &to, &mut |index, _| index == 0).unwrap_err();
        assert_eq!(stopped.code, ErrorCode::Cancelled);
        assert!(!to.exists());
    }
}

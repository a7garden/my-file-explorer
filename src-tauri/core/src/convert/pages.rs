//! PDF에서 고른 쪽만 새 PDF로 만든다.
//!
//! 일부만 보내려고 빼내는 것이라, 고르지 않은 쪽의 것이 파일 속에 숨어 남으면 안 된다. 그래서 옮길 것을 정해 두고 나머지는 옮기지
//! 않는다. 여러 쪽이 함께 쓰는 그림의 목록이나 양식의 칸처럼 섞여 있는 것은 고른 쪽의 것만 추린다.

use super::pdf::{array, chain, dict, lines, name_to_place, open, references, settle, Merged, DEEPEST};
use crate::{
    archive::pack::Progress,
    error::{AppError, ErrorCode, Result},
};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// 할 수 없는 까닭의 끝에 붙이는 말
const CANNOT: &str = "쪽을 빼낼 수 없습니다";

/// 쪽에 적힌 것 가운데 옮길 것. 만든 프로그램이 남긴 작업 내용이나 이어지는 글의 자리는 다른 쪽의 것을 담고 있기도 하다
const PAGE: [&[u8]; 13] = [
    b"Type",
    b"MediaBox",
    b"CropBox",
    b"BleedBox",
    b"TrimBox",
    b"ArtBox",
    b"Rotate",
    b"UserUnit",
    b"Resources",
    b"Contents",
    b"Annots",
    b"Group",
    b"Tabs",
];

/// 글에 적혀 있지 않아도 쓰이는 색
const DEFAULT_COLORS: [&[u8]; 3] = [b"DefaultGray", b"DefaultRGB", b"DefaultCMYK"];

/// 쪽을 그리는 글이 풀면 이보다 커지는 파일은 다루지 않는다
const LONGEST: usize = 512 << 20;

/// `file`에서 `picked`에 적은 쪽만 `to`에 적는다. 쪽은 1부터 세고, 늘 원래 차례대로 놓는다.
/// 할 수 없으면 적지 않고, 까닭을 돌려준다.
pub fn extract(file: &Path, picked: &[u32], to: &Path, progress: Progress) -> Result<Vec<(PathBuf, AppError)>> {
    if !progress(0, 0) {
        return Err(AppError::cancelled());
    }
    let document = match open(file, CANNOT).and_then(|document| only(document, picked)) {
        Ok(document) => document,
        // 디스크가 빠졌으면 돌아온 다음에 처음부터 다시 한다.
        Err(error) if error.code == ErrorCode::Disconnected => return Err(error.at(file)),
        Err(error) => return Ok(vec![(file.to_path_buf(), error.at(file))]),
    };
    if !progress(0, file.metadata().map_or(0, |meta| meta.len()) / 2) {
        return Err(AppError::cancelled());
    }
    let mut merged = Merged::new();
    merged.add(document, None);
    merged.write(to)?;
    Ok(Vec::new())
}

/// 고른 쪽만 남긴 문서
fn only(mut document: Document, picked: &[u32]) -> Result<Document> {
    let all: Vec<ObjectId> = document.page_iter().collect();
    if picked.is_empty() || picked.iter().any(|number| *number == 0 || *number as usize > all.len()) {
        return Err(AppError::unsupported("그사이에 쪽수가 달라졌습니다. 쪽을 다시 골라 주세요"));
    }
    let numbered = all.iter().copied().zip(1..);
    let kept: Vec<ObjectId> = numbered.filter(|(_, number)| picked.contains(number)).map(|(page, _)| page).collect();
    name_to_place(&mut document);
    settle(&mut document, &kept);
    let catalog = document.catalog().cloned().unwrap_or_default();
    let is_kept: HashSet<ObjectId> = kept.iter().copied().collect();
    let gone: Vec<ObjectId> = all.into_iter().filter(|page| !is_kept.contains(page)).collect();

    // 링크와 목차가 어디로 가는지는 쪽을 지우기 전에 본다.
    let outlines = document.new_object_id();
    let old = dict(&document, &catalog, b"Outlines").cloned().unwrap_or_default();
    let tops = keep_lines(&mut document, &old, &is_kept, &mut HashSet::new(), 0);
    chain(&mut document, &tops, outlines);
    for page in &kept {
        clean_page(&mut document, *page, &is_kept);
    }
    let form = keep_form(&mut document, &catalog, &kept, &gone);
    for page in &gone {
        document.objects.remove(page);
    }
    // 문서 전체를 가리키는 것을 따라 옛 내용이 딸려 오지 않게 한다.
    if let Ok(root) = document.trailer.get(b"Root").and_then(Object::as_reference) {
        document.objects.remove(&root);
    }

    let tree = document.new_object_id();
    for page in &kept {
        if let Ok(page) = document.get_dictionary_mut(*page) {
            page.set("Parent", tree);
        }
    }
    let kids: Vec<Object> = kept.iter().map(|page| (*page).into()).collect();
    let used = thin_all(&mut document, &kept)?;
    document
        .objects
        .insert(tree, dictionary! { "Type" => "Pages", "Count" => kids.len() as i64, "Kids" => kids }.into());
    let mut new = dictionary! { "Type" => "Catalog", "Pages" => tree };
    if let (Some(&first), Some(&last)) = (tops.first(), tops.last()) {
        document.objects.insert(outlines, dictionary! { "First" => first, "Last" => last }.into());
        new.set("Outlines", outlines);
    }
    if let Some(form) = form {
        new.set("AcroForm", form);
    }
    if let Some(layers) = keep_layers(&mut document, &catalog, &used) {
        new.set("OCProperties", layers);
    }
    let root = document.add_object(new);
    document.trailer.set("Root", root);
    Ok(document)
}

/// 이 이름으로 적힌 값이 `value`인지
fn is(of: &Dictionary, key: &[u8], value: &[u8]) -> bool {
    of.get(key).and_then(Object::as_name).is_ok_and(|name| name == value)
}

/// 링크나 목차의 줄이 가는 쪽. 다른 파일이나 웹으로 가면 없다
fn goes_to(document: &Document, from: &Dictionary) -> Option<ObjectId> {
    let jump = dict(document, from, b"A").filter(|action| is(action, b"S", b"GoTo"));
    let place = array(document, from, b"Dest").or_else(|| array(document, jump?, b"D"))?;
    place.first()?.as_reference().ok()
}

/// `top` 아래에서, 남길 쪽으로 가는 줄과 그 윗줄만 남긴다. 남긴 것을 차례대로 돌려준다.
fn keep_lines(
    document: &mut Document,
    top: &Dictionary,
    kept: &HashSet<ObjectId>,
    seen: &mut HashSet<ObjectId>,
    depth: usize,
) -> Vec<ObjectId> {
    let mut left = Vec::new();
    for id in lines(document, top) {
        let Some(line) = document.get_dictionary(id).ok().filter(|_| depth < DEEPEST && seen.insert(id)).cloned()
        else {
            continue;
        };
        let inside = keep_lines(document, &line, kept, seen, depth + 1);
        let place = goes_to(document, &line).filter(|page| kept.contains(page));
        if place.is_none() && inside.is_empty() {
            continue;
        }
        let is_kept = |key: &[u8]| match key {
            b"Title" | b"C" | b"F" => true,
            b"Dest" | b"A" => place.is_some(),
            _ => false,
        };
        let mut new: Dictionary = line.into_iter().filter(|(key, _)| is_kept(key)).collect();
        if let (Some(&first), Some(&last)) = (inside.first(), inside.last()) {
            new.set("First", first);
            new.set("Last", last);
            new.set("Count", -(inside.len() as i64));
            chain(document, &inside, id);
        }
        document.objects.insert(id, new.into());
        left.push(id);
    }
    left
}

/// 쪽에서 옮길 것만 남기고, 빼지 않은 쪽으로 가는 링크를 지운다.
fn clean_page(document: &mut Document, page: ObjectId, kept: &HashSet<ObjectId>) {
    let Ok(old) = document.get_dictionary(page).cloned() else { return };
    let notes = array(document, &old, b"Annots").cloned().unwrap_or_default();
    let mut left = Vec::new();
    for note in notes {
        let Ok((id, Object::Dictionary(own))) = document.dereference(&note) else { continue };
        let mut own = own.clone();
        let is_lost = goes_to(document, &own).is_some_and(|page| !kept.contains(&page))
            // 이어지는 글을 따라가는 것은 어느 쪽으로 갈지 알 수 없다.
            || dict(document, &own, b"A").is_some_and(|action| is(action, b"S", b"Thread"));
        if is_lost && is(&own, b"Subtype", b"Link") {
            continue;
        }
        if is_lost {
            own.remove(b"A");
            own.remove(b"Dest");
        }
        // 구조를 따라가면 문서 전체의 글이 딸려 온다.
        if let Some(mut action) = dict(document, &own, b"A").filter(|action| action.has(b"SD")).cloned() {
            action.remove(b"SD");
            own.set("A", action);
        }
        own.remove(b"PieceInfo");
        match id {
            Some(id) => {
                document.objects.insert(id, own.into());
                left.push(id.into());
            }
            None => left.push(own.into()),
        }
    }
    let mut new: Dictionary = old.into_iter().filter(|(key, _)| PAGE.contains(&key.as_slice())).collect();
    if left.is_empty() {
        new.remove(b"Annots");
    } else {
        new.set("Annots", left);
    }
    document.objects.insert(page, new.into());
}

/// 쪽에 놓인 양식의 칸과 메모
fn notes_on(document: &Document, pages: &[ObjectId]) -> Vec<ObjectId> {
    let pages = pages.iter().filter_map(|page| document.get_dictionary(*page).ok());
    let notes = pages.filter_map(|page| array(document, page, b"Annots")).flatten();
    notes.filter_map(|note| note.as_reference().ok()).collect()
}

/// 남길 쪽에 있는 칸과 그 칸을 묶는 것만 남긴 양식. 나머지 칸은 적어 넣은 값과 함께 지운다.
fn keep_form(
    document: &mut Document,
    catalog: &Dictionary,
    kept: &[ObjectId],
    gone: &[ObjectId],
) -> Option<Dictionary> {
    // 칸에서 위로 올라가며 묶는 것을 모은다.
    let mut left: HashSet<ObjectId> = HashSet::new();
    for note in notes_on(document, kept) {
        let mut next = Some(note);
        while let Some(id) = next.filter(|id| left.insert(*id)) {
            let field = document.get_dictionary(id).ok();
            // 메모에 딸린 창도 위를 가리키지만, 그것은 같은 쪽에 있는 메모다.
            next = field.and_then(|field| field.get(b"Parent").and_then(Object::as_reference).ok());
        }
    }
    let form = dict(document, catalog, b"AcroForm").cloned();
    let fields = form.as_ref().and_then(|form| array(document, form, b"Fields")).cloned().unwrap_or_default();
    // 남기지 않을 것을 찾는다. 단추가 가리키고 있어도 값이 딸려 오지 않도록 아예 지운다.
    let mut next: Vec<ObjectId> = fields.iter().filter_map(|field| field.as_reference().ok()).collect();
    next.extend(notes_on(document, gone));
    let mut seen = HashSet::new();
    while let Some(id) = next.pop() {
        if !seen.insert(id) {
            continue;
        }
        let kids = document.get_dictionary(id).ok().and_then(|field| array(document, field, b"Kids"));
        next.extend(kids.into_iter().flatten().filter_map(|kid| kid.as_reference().ok()));
        if !left.contains(&id) {
            document.objects.remove(&id);
        }
    }
    let is_left = |one: &Object| one.as_reference().is_ok_and(|id| left.contains(&id));
    for id in &left {
        let Ok(mut field) = document.get_dictionary(*id).cloned() else { continue };
        if let Some(kids) = array(document, &field, b"Kids") {
            field.set("Kids", kids.iter().filter(|kid| is_left(kid)).cloned().collect::<Vec<_>>());
        }
        // 서명은 문서 전체를 확인하는 것이라, 쪽을 빼면 맞지 않게 된다. 도장의 모양은 쪽에 남는다.
        // 적어 넣은 값은 글이나 이름이고, 사전으로 적은 것은 서명뿐이다.
        if dict(document, &field, b"V").is_some() {
            field.remove(b"V");
        }
        // 모두 지우는 단추는 남은 칸만 지우게 한다.
        if let Some(mut action) = dict(document, &field, b"A").cloned() {
            if let Some(list) = array(document, &action, b"Fields") {
                let list = list.iter().filter(|one| is_left(one) || one.as_str().is_ok()).cloned().collect::<Vec<_>>();
                action.set("Fields", list);
                field.set("A", action);
            }
        }
        document.objects.insert(*id, field.into());
    }
    let form = form?;
    let fields: Vec<Object> = fields.into_iter().filter(is_left).collect();
    if fields.is_empty() {
        return None;
    }
    let shared = dict(document, &form, b"DR").cloned().unwrap_or_default();
    let fonts: Dictionary =
        shared.into_iter().filter(|(kind, _)| matches!(kind.as_slice(), b"Font" | b"Encoding")).collect();
    let mut new: Dictionary =
        form.into_iter().filter(|(key, _)| matches!(key.as_slice(), b"DA" | b"Q" | b"NeedAppearances")).collect();
    new.set("Fields", fields);
    new.set("DR", fonts);
    Some(new)
}

/// 남길 쪽에서 쓰는 층만 남긴다. 층의 이름에도 글이 적혀 있다.
fn keep_layers(document: &mut Document, catalog: &Dictionary, used: &HashSet<ObjectId>) -> Option<Dictionary> {
    let all = dict(document, catalog, b"OCProperties")?.clone();
    let groups = only_used(document, array(document, &all, b"OCGs")?, used, 0);
    let now = dict(document, &all, b"D").cloned().unwrap_or_default();
    let mut new = Dictionary::new();
    for key in [&b"Order"[..], b"ON", b"OFF", b"RBGroups", b"Locked"] {
        if let Some(list) = array(document, &now, key) {
            new.set(key, only_used(document, list, used, 0));
        }
    }
    if let Ok(state) = now.get(b"BaseState") {
        new.set("BaseState", state.clone());
    }
    (!groups.is_empty()).then(|| dictionary! { "OCGs" => groups, "D" => new })
}

/// 목록에서 `used`에 있는 것만 남긴다. 안에 묶인 것도 추리고, 이름만 남은 묶음은 뺀다.
fn only_used(document: &Document, list: &[Object], used: &HashSet<ObjectId>, depth: usize) -> Vec<Object> {
    let mut left = Vec::new();
    for one in list {
        match (one, document.dereference(one)) {
            (_, Ok((_, Object::Array(inside)))) if depth < DEEPEST => {
                let inside = only_used(document, inside, used, depth + 1);
                if inside.iter().any(|one| !matches!(one, Object::String(..))) {
                    left.push(inside.into());
                }
            }
            (Object::Reference(id), _) if used.contains(id) => left.push(one.clone()),
            (Object::String(..), _) => left.push(one.clone()),
            _ => {}
        }
    }
    left
}

/// 쪽에서부터 따라가며, 그림과 글꼴의 목록을 실제로 쓰는 것만 남긴다. 닿은 것 모두를 돌려준다.
fn thin_all(document: &mut Document, pages: &[ObjectId]) -> Result<HashSet<ObjectId>> {
    let mut seen = HashSet::new();
    let mut next = pages.to_vec();
    while let Some(id) = next.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(object) = document.objects.get(&id) else { continue };
        let list = thin(document, object)?;
        let Some(object) = document.objects.get_mut(&id) else { continue };
        if let Object::Dictionary(own) | Object::Stream(Stream { dict: own, .. }) = object {
            // 그림을 만든 프로그램이 작업하던 문서를 통째로 남겨 두기도 한다.
            own.remove(b"PieceInfo");
            // 목록을 추린 다음에 따라가야 쓰지 않는 것에 닿지 않는다.
            if let Some(list) = list {
                own.set("Resources", list);
            }
        }
        references(object, &mut next);
    }
    Ok(seen)
}

/// `owner`가 쓰는 것만 남긴 그림과 글꼴의 목록. 목록을 갖고 있지 않으면 없다.
fn thin(document: &Document, owner: &Object) -> Result<Option<Dictionary>> {
    let own = match owner {
        Object::Dictionary(own) | Object::Stream(Stream { dict: own, .. }) => own,
        _ => return Ok(None),
    };
    let Some(list) = dict(document, own, b"Resources") else { return Ok(None) };
    let mut used: HashSet<Vec<u8>> = DEFAULT_COLORS.iter().map(|name| name.to_vec()).collect();
    let mut seen = HashSet::new();
    let mut next = vec![owner];
    while let Some(owner) = next.pop() {
        let mut found = HashSet::new();
        for stream in drawings(document, owner) {
            names(&read(stream)?, &mut found);
        }
        for name in found.into_iter().filter(|name| !used.contains(name)).collect::<Vec<_>>() {
            // 제 목록이 없는 것은 부르는 쪽의 목록을 함께 쓴다.
            for (_, kind) in list.iter() {
                let Ok((_, Object::Dictionary(kind))) = document.dereference(kind) else { continue };
                let Ok((Some(id), one)) = kind.get(&name).and_then(|one| document.dereference(one)) else { continue };
                let has_own = match one {
                    Object::Dictionary(own) | Object::Stream(Stream { dict: own, .. }) => own.has(b"Resources"),
                    _ => true,
                };
                if !has_own && seen.insert(id) {
                    next.push(one);
                }
            }
            used.insert(name);
        }
    }
    let left = list.iter().map(|(kind, all)| {
        let left = match document.dereference(all) {
            Ok((_, Object::Dictionary(all))) => {
                let is_used = |(name, _): &(&Vec<u8>, &Object)| used.contains(*name);
                all.iter().filter(is_used).map(|(name, one)| (name.clone(), one.clone())).collect::<Dictionary>().into()
            }
            _ => all.clone(),
        };
        (kind.clone(), left)
    });
    Ok(Some(left.collect()))
}

/// 이것을 그리는 글이 적힌 곳. 쪽과, 여러 번 쓰는 그림과, 그림으로 만든 글꼴이 저마다 다른 데에 적는다.
fn drawings<'a>(document: &'a Document, owner: &'a Object) -> Vec<&'a Stream> {
    let own = match owner {
        // 점으로 된 그림에는 글이 없다.
        Object::Stream(stream) if is(&stream.dict, b"Subtype", b"Image") => return Vec::new(),
        Object::Stream(stream) => return vec![stream],
        Object::Dictionary(own) => own,
        _ => return Vec::new(),
    };
    let mut found: Vec<&Object> = Vec::new();
    match own.get(b"Contents").and_then(|one| document.dereference(one)) {
        Ok((_, Object::Array(list))) => found.extend(list),
        Ok((_, one)) => found.push(one),
        Err(_) => {}
    }
    found.extend(dict(document, own, b"CharProcs").into_iter().flatten().map(|(_, one)| one));
    found.into_iter().filter_map(|one| document.dereference(one).ok()?.1.as_stream().ok()).collect()
}

/// 풀어 읽은 글. 읽지 못한 채로 추리면 쓰는 그림까지 빠진다.
fn read(stream: &Stream) -> Result<Vec<u8>> {
    let is_known = !stream.dict.has(b"Filter") || stream.filters().is_ok();
    let read = is_known.then(|| stream.decompressed_content_with_limit(LONGEST).ok()).flatten();
    read.ok_or_else(|| AppError::unsupported(format!("흔히 쓰지 않는 방법으로 만든 문서라 {CANNOT}")))
}

/// 글에 나오는 이름을 모두 모은다. 그림의 점이나 괄호 안의 글에 섞인 것까지 모이지만, 많이 모으는 것은 괜찮다.
fn names(text: &[u8], found: &mut HashSet<Vec<u8>>) {
    let is_end = |byte: &u8| matches!(byte, 0 | 9 | 10 | 12 | 13 | b' ' | b'%') || b"()<>[]{}".contains(byte);
    for part in text.split(|byte| *byte == b'/').skip(1) {
        let mut rest = &part[..part.iter().position(is_end).unwrap_or(part.len())];
        let mut name = Vec::with_capacity(rest.len());
        while let Some((&byte, after)) = rest.split_first() {
            // `#20`은 빈칸이다.
            let code = after.get(..2).filter(|_| byte == b'#').and_then(|code| std::str::from_utf8(code).ok());
            let code = code.and_then(|code| u8::from_str_radix(code, 16).ok());
            name.push(code.unwrap_or(byte));
            rest = if code.is_some() { &after[2..] } else { after };
        }
        found.insert(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::convert::pdf::tests::{book, lines_of, lock, text, title, Book};
    use lopdf::{text_string, Permissions};

    fn take(dir: &Path, book: &mut Book, pages: &[u32]) -> Document {
        let file = book.save(dir, "원본.pdf");
        let to = dir.join("빼냄");
        let failed = extract(&file, pages, &to, &mut |_, _| true).unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        Document::load(&to).unwrap()
    }

    /// 파일에 든 글 모두. 눌러 둔 것도 풀어서 본다.
    fn everything(document: &mut Document) -> String {
        document.decompress();
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).unwrap();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn words(text: &str) -> Object {
        Object::string_literal(text)
    }

    #[test]
    fn the_chosen_pages_come_in_their_own_order() {
        let tmp = tempfile::tempdir().unwrap();
        let mut whole = book(&["one", "two", "three", "four"]);
        let mut made = take(tmp.path(), &mut whole, &[3, 1, 3]);
        assert_eq!(made.page_iter().count(), 2);
        assert_eq!([1, 2].map(|page| text(&made, page)), ["one", "three"]);
        // 위에서 물려받던 크기와 방향이 그대로다.
        for page in made.page_iter() {
            let page = made.get_dictionary(page).unwrap();
            assert_eq!(page.get(b"MediaBox").unwrap().as_array().unwrap()[2].as_i64().unwrap(), 300);
            assert_eq!(page.get(b"Rotate").unwrap().as_i64().unwrap(), 90);
        }
        let all = everything(&mut made);
        assert!(all.contains("(one)") && !all.contains("two") && !all.contains("four"));
    }

    /// 고르지 않은 쪽에 이어질 수 있는 것을 모두 갖춘 문서. 1쪽과 3쪽의 것에는 `keep`, 나머지에는 `lose`가 들어 있다.
    fn tangled() -> Book {
        let mut book = book(&["keep first", "lose second", "keep third"]);
        let pages = book.pages.clone();
        let document = &mut book.document;
        let mut put = |object: Object| document.add_object(object);
        let picture = |name: &str| {
            let about = dictionary! { "Subtype" => "Image", "Width" => 1, "Height" => 1, "ColorSpace" => "DeviceGray" };
            Object::Stream(Stream::new(about, name.as_bytes().to_vec()))
        };
        let form = |own: Dictionary, text: &str| Object::Stream(Stream::new(own, text.as_bytes().to_vec()));
        let shown = put(picture("keep picture"));
        let inner = put(picture("keep inner picture"));
        let other = put(picture("lose picture"));
        let layer = put(dictionary! { "Type" => "OCG", "Name" => words("keep layer") }.into());
        let hidden = put(dictionary! { "Type" => "OCG", "Name" => words("lose layer") }.into());
        // 그림을 그리는 그림. 하나는 제 목록이 없어 쪽의 목록을 빌려 쓰고, 하나는 문서 전체의 목록을 가리킨다.
        let list = put(Object::Null);
        let borrows = put(form(dictionary! { "Subtype" => "Form" }, "/In#6Eer Do"));
        let work = dictionary! { "App" => dictionary! { "Private" => words("lose work") } };
        let owns = put(form(
            dictionary! { "Subtype" => "Form", "Resources" => list, "PieceInfo" => work.clone() },
            "q /Shown Do Q",
        ));
        let glyph = put(form(Dictionary::new(), "/Shown Do"));
        let drawn = put(dictionary! { "Type" => "Font", "Subtype" => "Type3", "Resources" => list,
        "CharProcs" => dictionary! { "a" => glyph } }
        .into());
        let font = put(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" }.into());
        let all = dictionary! {
            "Font" => dictionary! { "F1" => font, "Drawn" => drawn },
            "XObject" => dictionary! {
                "Shown" => shown, "Inner" => inner, "Other" => other, "Borrows" => borrows, "Owns" => owns,
            },
            "Properties" => dictionary! { "Layer" => layer, "Hidden" => hidden },
        };
        let contents = [
            "BT /F1 12 Tf (keep first) Tj /Drawn 9 Tf (a) Tj ET /Borrows Do /Owns Do /OC /Layer BDC EMC",
            "BT /F1 12 Tf (lose second) Tj ET /Other Do /OC /Hidden BDC EMC",
            "BT /F1 12 Tf (keep third) Tj ET",
        ];
        let contents = contents.map(|text| put(form(Dictionary::new(), text)));

        // 두 칸이 한 묶음에 들어 있고, 단추는 둘 다 가리킨다.
        let (group, sign, root) = (put(Object::Null), put(Object::Null), put(Object::Null));
        let field = |name: &str, page: usize| {
            dictionary! { "Subtype" => "Widget", "FT" => "Tx", "T" => words(name), "Parent" => group,
            "V" => words(&format!("{name} value")), "P" => pages[page] }
        };
        let near = put(field("keep field", 0).into());
        let far = put(field("lose field", 1).into());
        let lone = put(field("lose lone field", 1).into());
        let reset = dictionary! { "S" => "ResetForm", "Fields" => vec![near.into(), far.into(), lone.into()] };
        let button =
            put(dictionary! { "Subtype" => "Widget", "FT" => "Btn", "T" => words("keep button"), "A" => reset }.into());

        // 문서의 구조에는 쪽마다의 글이 다시 적혀 있다.
        let second =
            put(dictionary! { "Type" => "StructElem", "ActualText" => words("lose actual text"), "Pg" => pages[1] }
                .into());
        let third = put(dictionary! { "Type" => "StructElem", "P" => second, "Pg" => pages[2] }.into());
        let link = |place: Dictionary| {
            let mut own = dictionary! { "Type" => "Annot", "Subtype" => "Link" };
            own.extend(&place);
            own
        };
        let to = |page: usize| Object::from(vec![pages[page].into(), "Fit".into()]);
        let links = [
            link(dictionary! { "Dest" => to(1), "Contents" => words("lose link") }),
            link(
                dictionary! { "A" => dictionary! { "S" => "GoTo", "D" => words("second") }, "Contents" => words("lose named link") },
            ),
            link(
                dictionary! { "A" => dictionary! { "S" => "GoTo", "D" => to(2), "SD" => vec![third.into(), "Fit".into()] }, "Contents" => words("keep link") },
            ),
            link(dictionary! { "A" => dictionary! { "S" => "URI", "URI" => words("https://keep.example") } }),
        ];
        let mut notes: Vec<Object> = links.into_iter().map(|link| put(link.into()).into()).collect();
        notes.extend([near.into(), button.into(), sign.into()]);
        let note = put(dictionary! { "Subtype" => "Text", "Contents" => words("lose note"), "P" => pages[1] }.into());

        let bead = put(Object::Null);
        let thread = put(dictionary! { "F" => bead, "I" => dictionary! { "Title" => words("lose thread") } }.into());
        let line = |name: &str, more: Dictionary| {
            let mut own = dictionary! { "Title" => words(name), "Parent" => root };
            own.extend(&more);
            own
        };
        let [a, b, c, d, e] = [(); 5].map(|()| put(Object::Null));
        let info = put(dictionary! { "Title" => words("lose document title") }.into());
        let file = put(form(Dictionary::new(), "lose attached file"));
        let sheet =
            dictionary! { "Type" => "Filespec", "F" => words("lose.xlsx"), "EF" => dictionary! { "F" => file } };
        let named = dictionary! {
            "Dests" => dictionary! { "Names" => vec![words("second"), to(1)] },
            "EmbeddedFiles" => dictionary! { "Names" => vec![words("lose.xlsx"), sheet.into()] },
            "JavaScript" => dictionary! { "Names" => vec![words("lose script"), Object::Null] },
        };
        let catalog = book.root();
        let signed = dictionary! { "Type" => "Sig", "Reference" => vec![dictionary! { "Data" => catalog }.into()] };
        let later = [
            (list, all.into()),
            (group, dictionary! { "T" => words("keep group"), "Kids" => vec![near.into(), far.into()] }.into()),
            (
                sign,
                dictionary! { "Subtype" => "Widget", "FT" => "Sig", "T" => words("keep sign"), "V" => signed }.into(),
            ),
            (bead, dictionary! { "T" => thread, "P" => pages[1], "N" => bead, "V" => bead }.into()),
            (root, dictionary! { "First" => a, "Last" => d, "Count" => 5 }.into()),
            (a, line("keep one", dictionary! { "Next" => b, "Dest" => to(0) }).into()),
            (
                b,
                line(
                    "keep chapter",
                    dictionary! { "Prev" => a, "Next" => d, "First" => c, "Last" => e, "Count" => 2, "Dest" => to(1) },
                )
                .into(),
            ),
            (c, line("lose inside", dictionary! { "Parent" => b, "Next" => e, "Dest" => to(1) }).into()),
            (e, line("keep inside", dictionary! { "Parent" => b, "Prev" => c, "Dest" => to(2), "SE" => third }).into()),
            (
                d,
                line(
                    "lose last",
                    dictionary! { "Prev" => b, "A" => dictionary! { "S" => "GoTo", "D" => words("second") } },
                )
                .into(),
            ),
        ];
        later.into_iter().for_each(|(id, object)| drop(book.document.objects.insert(id, object)));
        for (at, page) in pages.iter().enumerate() {
            let page = book.document.get_dictionary_mut(*page).unwrap();
            page.set("Resources", list);
            page.set("Contents", contents[at]);
            page.set("B", vec![bead.into()]);
            page.set("PieceInfo", work.clone());
        }
        book.document.get_dictionary_mut(pages[0]).unwrap().set("Annots", notes);
        book.document.get_dictionary_mut(pages[1]).unwrap().set("Annots", vec![far.into(), lone.into(), note.into()]);
        book.document.trailer.set("Info", info);
        let fields: Vec<Object> = [group, lone, button, sign].map(Object::from).to_vec();
        let order =
            vec![vec![words("lose layers"), hidden.into()].into(), vec![words("keep layers"), layer.into()].into()];
        let own = book.catalog();
        own.set("Outlines", root);
        own.set("Names", named);
        own.set("Threads", vec![thread.into()]);
        own.set("StructTreeRoot", dictionary! { "K" => vec![second.into(), third.into()] });
        own.set("AcroForm", dictionary! { "Fields" => fields, "XFA" => words("lose whole form") });
        let now = dictionary! { "Order" => order, "OFF" => vec![layer.into(), hidden.into()] };
        own.set("OCProperties", dictionary! { "OCGs" => vec![layer.into(), hidden.into()], "D" => now });
        book
    }

    #[test]
    fn nothing_from_the_other_pages_hides_in_the_new_file() {
        let tmp = tempfile::tempdir().unwrap();
        let mut whole = tangled();
        let before = everything(&mut whole.document.clone());
        let lost: Vec<&str> = before.split("lose").skip(1).map(|rest| &rest[..rest.len().min(12)]).collect();
        assert!(lost.len() > 20, "숨을 데를 넉넉히 만들었다: {lost:?}");
        let mut made = take(tmp.path(), &mut whole, &[1, 3]);
        assert_eq!([1, 2].map(|page| text(&made, page).contains("keep")), [true; 2]);
        let all = everything(&mut made);
        let left: Vec<&str> = all.match_indices("lose").map(|(at, _)| &all[at..(at + 24).min(all.len())]).collect();
        assert!(left.is_empty(), "{left:?}");
        // 맞지 않게 된 서명과, 없어진 칸을 가리키던 자리도 남지 않는다.
        assert!(!all.contains("/Type/Sig") && !all.contains("null null"));
        let is_group =
            |own: &&Dictionary| own.get(b"T").and_then(Object::as_str).is_ok_and(|name| name == b"keep group");
        let group = made.objects.values().filter_map(|object| object.as_dict().ok()).find(is_group).unwrap();
        assert_eq!(array(&made, group, b"Kids").unwrap().len(), 1);
        // 고른 쪽의 것은 하나도 빠지지 않는다.
        for kept in [
            "keep first",
            "keep third",
            "keep picture",
            "keep inner picture",
            "keep layer",
            "keep layers",
            "keep field",
            "keep field value",
            "keep group",
            "keep button",
            "keep sign",
            "keep link",
            "https://keep.example",
            "keep one",
            "keep chapter",
            "keep inside",
        ] {
            assert!(all.contains(kept), "{kept}");
        }
    }

    #[test]
    fn links_and_chapters_still_lead_to_the_pages_that_are_left() {
        let tmp = tempfile::tempdir().unwrap();
        let made = take(tmp.path(), &mut tangled(), &[1, 3]);
        let pages: Vec<ObjectId> = made.page_iter().collect();
        let first = made.get_dictionary(pages[0]).unwrap();
        let notes: Vec<&Dictionary> = array(&made, first, b"Annots")
            .unwrap()
            .iter()
            .map(|note| made.dereference(note).unwrap().1.as_dict().unwrap())
            .collect();
        assert_eq!(notes.iter().filter_map(|note| goes_to(&made, note)).collect::<Vec<_>>(), [pages[1]]);
        assert_eq!(notes.len(), 5, "빼지 않은 쪽으로 가는 링크 둘이 없다");
        let tops = lines_of(&made, dict(&made, made.catalog().unwrap(), b"Outlines").unwrap());
        assert_eq!(tops.iter().map(|line| title(line)).collect::<Vec<_>>(), ["keep one", "keep chapter"]);
        // 제 쪽은 빠졌어도 아래에 남은 줄이 있으면 제목만 남는다.
        assert_eq!([goes_to(&made, tops[0]), goes_to(&made, tops[1])], [Some(pages[0]), None]);
        let inside = lines_of(&made, tops[1]);
        assert_eq!((inside.len(), goes_to(&made, inside[0])), (1, Some(pages[1])));
        // 층은 고른 쪽에서 쓰는 것만, 꺼져 있던 대로 남는다.
        let layers = dict(&made, made.catalog().unwrap(), b"OCProperties").unwrap();
        assert_eq!(array(&made, layers, b"OCGs").unwrap().len(), 1);
        assert_eq!(array(&made, dict(&made, layers, b"D").unwrap(), b"OFF").unwrap().len(), 1);
    }

    #[test]
    fn a_document_without_anything_extra_stays_plain() {
        let tmp = tempfile::tempdir().unwrap();
        let mut whole = book(&["one", "two"]);
        let root = whole.document.new_object_id();
        whole.document.objects.insert(root, dictionary! { "Title" => text_string("없음") }.into());
        let made = take(tmp.path(), &mut whole, &[2]);
        let catalog = made.catalog().unwrap();
        for key in [&b"Outlines"[..], b"AcroForm", b"OCProperties", b"Names"] {
            assert!(!catalog.has(key));
        }
    }

    #[test]
    fn what_cannot_be_taken_out_says_why() {
        let tmp = tempfile::tempdir().unwrap();
        let why = |file: &Path, pages: &[u32]| {
            let to = tmp.path().join("빼냄");
            let failed = extract(file, pages, &to, &mut |_, _| true).unwrap();
            assert!(!to.exists());
            failed.into_iter().map(|(_, error)| (error.code, error.message)).next().unwrap()
        };
        let good = book(&["one", "two"]).save(tmp.path(), "가.pdf");
        for pages in [&[][..], &[0], &[3], &[1, 3]] {
            assert_eq!(why(&good, pages).0, ErrorCode::Unsupported);
        }
        let mut closed = book(&["one"]);
        lock(&mut closed, "1234", Permissions::all());
        let (code, message) = why(&closed.save(tmp.path(), "암호.pdf"), &[1]);
        assert_eq!((code, message.as_str()), (ErrorCode::Unsupported, "암호가 걸려 있어 쪽을 빼낼 수 없습니다"));
        assert_eq!(why(&tmp.path().join("없음.pdf"), &[1]).0, ErrorCode::NotFound);
        // 풀 줄 모르는 방법으로 누른 글이 있으면, 쓰는 그림까지 빠질 수 있어 하지 않는다.
        let mut odd = book(&["one"]);
        let page = odd.pages[0];
        let text = odd.document.get_dictionary(page).unwrap().get(b"Contents").unwrap().as_reference().unwrap();
        let text = odd.document.get_object_mut(text).unwrap().as_stream_mut().unwrap();
        text.dict.set("Filter", "JBIG2Decode");
        assert!(why(&odd.save(tmp.path(), "드묾.pdf"), &[1]).1.ends_with(CANNOT));
        let to = tmp.path().join("빼냄");
        let stopped = extract(&good, &[1], &to, &mut |_, read| read == 0).unwrap_err();
        assert_eq!((stopped.code, to.exists()), (ErrorCode::Cancelled, false));
    }

    #[test]
    fn names_are_read_the_way_they_are_written() {
        let mut found = HashSet::new();
        names(b"/A#20b Do(/in text)Tj /C#D/E<</F 1>>#x /#zz", &mut found);
        let mut found: Vec<String> =
            found.into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect();
        found.sort();
        assert_eq!(found, ["#zz", "A b", "C#D", "E", "F", "in"]);
    }
}

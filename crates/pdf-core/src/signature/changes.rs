//! What the revisions saved after a signature changed.
//!
//! The document as it was signed is compared with the document as it is, from the catalog
//! down: every value reachable from it that differs is put down to something a signer may
//! allow (a field filled in, an annotation, another signature), or it is a change that
//! is not allowed. What nothing here recognizes counts as not allowed, so a change can't
//! hide by being unusual (pdf-insecurity.org collects how others were fooled).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use mupdf::pdf::{PdfDocument, PdfObject};

use crate::error::Result;
use crate::{ffi, forms, objects};

/// What a change was.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeKind {
    /// Pages added, deleted or moved.
    Pages,
    /// What a page shows, its size or its resources.
    PageContent,
    FieldAdded,
    /// A field changed other than by filling it in, or removed, or a signature taken away.
    FieldChanged,
    /// A change nothing else here describes: attachments, scripts, layers, page links…
    Other,
    Bookmarks,
    PageLabels,
    AnnotationAdded,
    AnnotationChanged,
    AnnotationRemoved,
    FieldFilled,
    /// Another signature or timestamp.
    Signed,
    /// Another one, in a field made for it that shows on a page: it can cover what was
    /// signed, as an annotation can.
    SignatureAdded,
    /// The structure that screen readers use.
    Tags,
    /// The title, author and dates.
    Details,
    /// Certificates and revocation answers kept to check signatures later.
    ValidationData,
}

/// One kind of change in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    /// The page (0-based), for what is on one.
    pub page: Option<usize>,
    /// The field's name, for a field.
    pub field: Option<String>,
    /// How many of them.
    pub count: usize,
    /// The signature allows it.
    pub allowed: bool,
}

/// What a signature allows to change after it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limits {
    /// `/DocMDP /P`: 1 nothing, 2 filling in and signing, 3 annotations too. Without one,
    /// as 3, which is how Acrobat takes it.
    pub permission: Option<u8>,
    pub locked: Locked,
}

/// Fields a signature locks (`/FieldMDP`, `/Lock`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Locked {
    #[default]
    None,
    All,
    These(Vec<String>),
    AllBut(Vec<String>),
}

impl Locked {
    pub(super) fn holds(&self, name: &str) -> bool {
        // A name locks the fields under it too.
        let named = |list: &[String]| {
            list.iter().any(|n| {
                name.strip_prefix(n.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
            })
        };
        match self {
            Locked::None => false,
            Locked::All => true,
            Locked::These(list) => named(list),
            Locked::AllBut(list) => !named(list),
        }
    }
}

impl Limits {
    pub(super) fn allow(&self, kind: &ChangeKind, field: Option<&str>) -> bool {
        let permission = self.permission.unwrap_or(3);
        match kind {
            ChangeKind::Details | ChangeKind::ValidationData => true,
            ChangeKind::Signed | ChangeKind::Tags => permission >= 2,
            ChangeKind::FieldFilled => {
                permission >= 2 && !field.is_some_and(|name| self.locked.holds(name))
            }
            ChangeKind::AnnotationAdded
            | ChangeKind::AnnotationChanged
            | ChangeKind::AnnotationRemoved
            | ChangeKind::SignatureAdded => permission >= 3,
            _ => false,
        }
    }
}

/// The changes from `old`, a revision of `new`, to `new`, as `limits` judge them.
pub fn between(old: &PdfDocument, new: &PdfDocument, limits: &Limits) -> Result<Vec<Change>> {
    let mut diff = Diff {
        old,
        new,
        changed: changed_objects(old, new)?,
        clean: HashSet::new(),
        pages: HashSet::new(),
        found: BTreeMap::new(),
    };
    if !diff.changed.is_empty() {
        diff.trailer()?;
    }
    Ok(diff
        .found
        .into_iter()
        .map(|((kind, page, field), count)| Change {
            allowed: limits.allow(&kind, field.as_deref()),
            kind,
            page,
            field,
            count,
        })
        .collect())
}

/// The objects that are not in `new` as they are in `old`.
fn changed_objects(old: &PdfDocument, new: &PdfDocument) -> Result<HashSet<i32>> {
    let len = old.xref_len()?.max(new.xref_len()?);
    let mut moved = Vec::new();
    let mut moved_set = HashSet::new();
    let mut held = Vec::new();
    for num in 1..i32::try_from(len).unwrap_or(i32::MAX) {
        let place = ffi::object_place(new, num)?;
        if place != ffi::object_place(old, num)? {
            moved.push(num);
            moved_set.insert(num);
        } else if let Some(container) = place.container() {
            held.push((num, container));
        }
    }
    // An object still in its place in an object stream that is itself another one now.
    moved.extend(
        held.into_iter()
            .filter(|(_, container)| moved_set.contains(container))
            .map(|(num, _)| num),
    );
    // Writers write objects again without changing them.
    let mut changed = HashSet::new();
    for num in moved {
        if !same_object(old, new, num)? {
            changed.insert(num);
        }
    }
    Ok(changed)
}

fn load(doc: &PdfDocument, num: i32) -> Result<Option<PdfObject>> {
    Ok(doc.new_indirect(num, 0)?.resolve()?)
}

fn same_object(old: &PdfDocument, new: &PdfDocument, num: i32) -> Result<bool> {
    let (a, b) = (doc_ref(old, num)?, doc_ref(new, num)?);
    if !same_value(a.resolve()?.as_ref(), b.resolve()?.as_ref(), 0)? {
        return Ok(false);
    }
    Ok(match (a.is_stream()?, b.is_stream()?) {
        (false, false) => true,
        (true, true) => a.read_raw_stream()? == b.read_raw_stream()?,
        _ => false,
    })
}

fn doc_ref(doc: &PdfDocument, num: i32) -> Result<PdfObject> {
    Ok(doc.new_indirect(num, 0)?)
}

/// Whether two values are written alike; references are alike if they name one object.
fn same(a: Option<&PdfObject>, b: Option<&PdfObject>) -> Result<bool> {
    same_value(a, b, 0)
}

fn same_value(a: Option<&PdfObject>, b: Option<&PdfObject>, depth: usize) -> Result<bool> {
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (None, None) => return Ok(true),
        (Some(one), None) | (None, Some(one)) => return Ok(one.is_null()?),
    };
    // Past any nesting a file needs: called different, which is the safe answer.
    if depth > 100 {
        return Ok(false);
    }
    if a.is_indirect()? || b.is_indirect()? {
        return Ok(a.is_indirect()? && b.is_indirect()? && a.as_indirect()? == b.as_indirect()?);
    }
    if a.is_dict()? {
        if !b.is_dict()? {
            return Ok(false);
        }
        let entries = objects::dict_entries(a)?;
        if entries.len() != objects::dict_entries(b)?.len() {
            return Ok(false);
        }
        for (key, value) in entries {
            let key = key.as_name()?;
            if !same_value(Some(&value), get(b, &key)?.as_ref(), depth + 1)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if a.is_array()? {
        if !b.is_array()? || a.len()? != b.len()? {
            return Ok(false);
        }
        for i in 0..i32::try_from(a.len()?).unwrap_or(i32::MAX) {
            if !same_value(
                a.get_array(i)?.as_ref(),
                b.get_array(i)?.as_ref(),
                depth + 1,
            )? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(if a.is_name()? {
        b.is_name()? && a.as_name()? == b.as_name()?
    } else if a.is_string()? {
        b.is_string()? && a.as_bytes()? == b.as_bytes()?
    } else if a.is_number()? {
        b.is_number()? && a.as_float()? == b.as_float()?
    } else if a.is_bool()? {
        b.is_bool()? && a.as_bool()? == b.as_bool()?
    } else {
        a.is_null()? && b.is_null()?
    })
}

/// `dict[key]`, for a key that may be any bytes.
fn get(dict: &PdfObject, key: &[u8]) -> Result<Option<PdfObject>> {
    if let Ok(key) = std::str::from_utf8(key) {
        return Ok(dict.get_dict(key)?);
    }
    for (k, v) in objects::dict_entries(dict)? {
        if k.as_name()? == key {
            return Ok(Some(v));
        }
    }
    Ok(None)
}

/// Every key of two dictionaries, with its value in each.
type Pairs = Vec<(Vec<u8>, Option<PdfObject>, Option<PdfObject>)>;

fn pairs(old: Option<&PdfObject>, new: Option<&PdfObject>) -> Result<Pairs> {
    let mut keys = BTreeSet::new();
    for dict in [old, new].into_iter().flatten() {
        for (key, _) in objects::dict_entries(dict)? {
            keys.insert(key.as_name()?);
        }
    }
    keys.into_iter()
        .map(|key| {
            let value = |dict: Option<&PdfObject>| match dict {
                Some(d) if d.is_dict()? => get(d, &key),
                _ => Ok(None),
            };
            Ok((key.clone(), value(old)?, value(new)?))
        })
        .collect()
}

fn child(dict: Option<&PdfObject>, key: &str) -> Result<Option<PdfObject>> {
    Ok(match dict {
        Some(d) if d.is_dict()? => d.get_dict(key)?,
        _ => None,
    })
}

fn number(obj: &PdfObject) -> Result<Option<i32>> {
    Ok(if obj.is_indirect()? {
        Some(obj.as_indirect()?)
    } else {
        None
    })
}

/// An annotation's own keys that lead back up or across to what is compared in its place.
/// (Only an annotation's own: anywhere deeper, `/P` can be the name of a font.)
const LINKS: [&[u8]; 4] = [b"P", b"Parent", b"Popup", b"IRT"];

struct Diff<'a> {
    old: &'a PdfDocument,
    new: &'a PdfDocument,
    changed: HashSet<i32>,
    /// Objects from which nothing changed is reached.
    clean: HashSet<i32>,
    /// The pages, old and new: compared as pages, and not again where something links to
    /// one.
    pages: HashSet<i32>,
    found: BTreeMap<(ChangeKind, Option<usize>, Option<String>), usize>,
}

impl Diff<'_> {
    fn add(&mut self, kind: ChangeKind) {
        self.found.entry((kind, None, None)).or_insert(1);
    }

    fn add_on(&mut self, kind: ChangeKind, page: usize) {
        *self.found.entry((kind, Some(page), None)).or_insert(0) += 1;
    }

    fn add_field(&mut self, kind: ChangeKind, page: Option<usize>, field: String) {
        // A field of several widgets is one change.
        let known = self
            .found
            .keys()
            .any(|(k, _, f)| *k == kind && f.as_ref() == Some(&field));
        if !known {
            self.found.insert((kind, page, Some(field)), 1);
        }
    }

    /// Whether the value differs: written otherwise, or leading to an object that changed.
    fn differs(&mut self, old: Option<&PdfObject>, new: Option<&PdfObject>) -> Result<bool> {
        if !same(old, new)? {
            return Ok(true);
        }
        match new {
            Some(new) => self.leads_to_change(new),
            None => Ok(false),
        }
    }

    /// Whether anything reached from `from` changed. Pages are not entered.
    fn leads_to_change(&mut self, from: &PdfObject) -> Result<bool> {
        let mut seen: HashSet<i32> = HashSet::new();
        let mut todo = vec![from.clone()];
        while let Some(obj) = todo.pop() {
            let obj = match number(&obj)? {
                Some(num) => {
                    // Pages first: a changed page is a page's change wherever it is
                    // linked from, unless something passes it off as a stream.
                    if self.pages.contains(&num) && !obj.is_stream()? {
                        continue;
                    }
                    if self.changed.contains(&num) {
                        return Ok(true);
                    }
                    if self.clean.contains(&num) || !seen.insert(num) {
                        continue;
                    }
                    match obj.resolve()? {
                        Some(o) => o,
                        None => continue,
                    }
                }
                None => obj,
            };
            if obj.is_dict()? {
                todo.extend(objects::dict_entries(&obj)?.into_iter().map(|(_, v)| v));
            } else if obj.is_array()? {
                todo.extend(objects::array_items(&obj)?);
            }
        }
        self.clean.extend(seen);
        Ok(false)
    }

    fn trailer(&mut self) -> Result<()> {
        let (old, new) = (self.old.trailer()?, self.new.trailer()?);
        // The pages first, so that what links to them is told apart from them.
        let old_pages = page_numbers(self.old)?;
        let new_pages = page_numbers(self.new)?;
        self.pages.extend(old_pages.iter().chain(&new_pages));
        let (old_info, new_info) = (old.get_dict("Info")?, new.get_dict("Info")?);
        if self.differs(old_info.as_ref(), new_info.as_ref())? {
            self.add(ChangeKind::Details);
        }
        let (old_crypt, new_crypt) = (old.get_dict("Encrypt")?, new.get_dict("Encrypt")?);
        if self.differs(old_crypt.as_ref(), new_crypt.as_ref())? {
            self.add(ChangeKind::Other);
        }
        let (old_root, new_root) = (self.old.catalog()?, self.new.catalog()?);
        for (key, a, b) in pairs(Some(&old_root), Some(&new_root))? {
            let kind = match key.as_slice() {
                b"Pages" => {
                    self.page_tree(a.as_ref(), b.as_ref(), 0)?;
                    continue;
                }
                b"AcroForm" => {
                    self.form(a.as_ref(), b.as_ref())?;
                    continue;
                }
                b"DSS" => ChangeKind::ValidationData,
                b"Metadata" | b"Version" | b"Extensions" | b"PieceInfo" => ChangeKind::Details,
                b"Outlines" => ChangeKind::Bookmarks,
                b"PageLabels" => ChangeKind::PageLabels,
                b"StructTreeRoot" | b"MarkInfo" => ChangeKind::Tags,
                _ => ChangeKind::Other,
            };
            if self.differs(a.as_ref(), b.as_ref())? {
                self.add(kind);
            }
        }
        if old_pages != new_pages {
            self.add(ChangeKind::Pages);
        }
        let mut widgets = HashSet::new();
        for (page, num) in new_pages.iter().enumerate() {
            if old_pages.contains(num) {
                self.page(page, *num, &mut widgets)?;
            }
        }
        self.fields_without_page(&widgets)
    }

    /// The nodes above the pages, whose size, turning and resources pages inherit.
    fn page_tree(
        &mut self,
        old: Option<&PdfObject>,
        new: Option<&PdfObject>,
        depth: usize,
    ) -> Result<()> {
        if depth > forms::MAX_DEPTH {
            return Ok(());
        }
        for (key, a, b) in pairs(old, new)? {
            match key.as_slice() {
                b"Kids" => {
                    let (a, b) = (items(a.as_ref())?, items(b.as_ref())?);
                    for kid in &b {
                        let Some(num) = number(kid)? else { continue };
                        if self.pages.contains(&num) {
                            continue;
                        }
                        let before = a
                            .iter()
                            .find(|k| matches!(number(k), Ok(Some(n)) if n == num));
                        self.page_tree(before, Some(kid), depth + 1)?;
                    }
                }
                b"Count" | b"Parent" | b"Type" => {}
                _ => {
                    if self.differs(a.as_ref(), b.as_ref())? {
                        self.add(ChangeKind::PageContent);
                    }
                }
            }
        }
        Ok(())
    }

    fn page(&mut self, page: usize, num: i32, widgets: &mut HashSet<i32>) -> Result<()> {
        let (old, new) = (load(self.old, num)?, load(self.new, num)?);
        // A page is a dictionary; a stream in its place is something else.
        if doc_ref(self.new, num)?.is_stream()? {
            self.add_on(ChangeKind::PageContent, page);
        }
        let mut content = false;
        for (key, a, b) in pairs(old.as_ref(), new.as_ref())? {
            match key.as_slice() {
                b"Annots" => self.annotations(page, a.as_ref(), b.as_ref(), widgets)?,
                // Where it is, when it changed, and what readers don't show.
                b"Parent" | b"LastModified" | b"PieceInfo" | b"StructParents" | b"Tabs" => {}
                _ => content |= self.differs(a.as_ref(), b.as_ref())?,
            }
        }
        if content {
            self.add_on(ChangeKind::PageContent, page);
        }
        Ok(())
    }

    fn annotations(
        &mut self,
        page: usize,
        old: Option<&PdfObject>,
        new: Option<&PdfObject>,
        widgets: &mut HashSet<i32>,
    ) -> Result<()> {
        let (old, new) = (items(old)?, items(new)?);
        let mut before: BTreeMap<i32, PdfObject> = BTreeMap::new();
        let mut direct = (Vec::new(), Vec::new());
        for a in old {
            match number(&a)? {
                Some(num) => drop(before.insert(num, a)),
                None => direct.0.push(a),
            }
        }
        for a in new {
            let Some(num) = number(&a)? else {
                direct.1.push(a);
                continue;
            };
            let was = before.remove(&num);
            if is_widget(&a)? {
                widgets.insert(num);
                self.widget(Some(page), was.as_ref(), Some(&a))?;
                continue;
            }
            match &was {
                Some(was) if is_widget(was)? => {
                    self.widget(Some(page), Some(was), None)?;
                    self.add_on(ChangeKind::AnnotationAdded, page);
                }
                Some(was) if self.annotation_differs(was, &a)? => {
                    self.add_on(ChangeKind::AnnotationChanged, page);
                }
                Some(_) => {}
                // A comment's window comes with it.
                None if is_kind(&a, b"Popup")? => {}
                None => self.add_on(ChangeKind::AnnotationAdded, page),
            }
        }
        for (num, gone) in before {
            if is_widget(&gone)? {
                widgets.insert(num);
                self.widget(Some(page), Some(&gone), None)?;
            } else if !is_kind(&gone, b"Popup")? {
                self.add_on(ChangeKind::AnnotationRemoved, page);
            }
        }
        // Annotations written into the page itself have no number to know them by.
        let mut alike = direct.0.len() == direct.1.len();
        for (a, b) in direct.0.iter().zip(&direct.1) {
            alike = alike && !self.differs(Some(a), Some(b))?;
        }
        if !alike {
            self.add_on(ChangeKind::AnnotationChanged, page);
        }
        Ok(())
    }

    fn annotation_differs(&mut self, old: &PdfObject, new: &PdfObject) -> Result<bool> {
        for (key, a, b) in pairs(Some(old), Some(new))? {
            // The links to its page and thread are compared as written only.
            let differs = if LINKS.contains(&key.as_slice()) {
                key != b"Popup" && !same(a.as_ref(), b.as_ref())?
            } else {
                self.differs(a.as_ref(), b.as_ref())?
            };
            if differs {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// A field's box on a page, and the field with it.
    fn widget(
        &mut self,
        page: Option<usize>,
        old: Option<&PdfObject>,
        new: Option<&PdfObject>,
    ) -> Result<()> {
        let Some(new) = new else {
            if let Some(old) = old {
                let name = forms::full_name(old)?;
                self.add_field(ChangeKind::FieldChanged, page, name);
            }
            return Ok(());
        };
        let name = forms::full_name(new)?;
        let Some(old) = old else {
            // Signing a document without a field for it makes one.
            let acts = new.get_dict("A")?.is_some() || new.get_dict("AA")?.is_some();
            let kind = match signature_value(new)? {
                Some(value) if !acts => {
                    // A time stamp proves the signatures before it for longer, and is
                    // allowed whatever they allow, as long as it shows nothing
                    // (ISO 32000-2, 12.8.2.2).
                    match (shows_nothing(new)?, is_time_stamp(&value)?) {
                        (true, true) => ChangeKind::ValidationData,
                        (true, false) => ChangeKind::Signed,
                        (false, _) => ChangeKind::SignatureAdded,
                    }
                }
                _ => ChangeKind::FieldAdded,
            };
            self.add_field(kind, page, name);
            return Ok(());
        };
        let was_signed = signature_value(old)?;
        let now_signed = signature_value(new)?;
        let mut filled = false;
        let mut changed = false;
        let mut levels = vec![(Some(old.clone()), Some(new.clone()))];
        // The fields above it, whose values and flags it has.
        for _ in 0..forms::MAX_DEPTH {
            let Some((a, b)) = levels.last() else { break };
            let above = (child(a.as_ref(), "Parent")?, child(b.as_ref(), "Parent")?);
            if above.0.is_none() && above.1.is_none() {
                break;
            }
            levels.push(above);
        }
        for (a, b) in levels {
            for (key, a, b) in pairs(a.as_ref(), b.as_ref())? {
                match key.as_slice() {
                    b"V" if was_signed.is_some() && now_signed.is_some() => {
                        filled |= self.signature_differs(a.as_ref(), b.as_ref())?;
                    }
                    b"V" | b"AS" | b"AP" | b"I" | b"RV" => {
                        filled |= self.differs(a.as_ref(), b.as_ref())?;
                    }
                    // When it changed; its kids and page are compared in their places.
                    b"M" | b"Kids" | b"StructParent" => {}
                    b"P" | b"Parent" => changed |= !same(a.as_ref(), b.as_ref())?,
                    _ => changed |= self.differs(a.as_ref(), b.as_ref())?,
                }
            }
        }
        if filled {
            match (was_signed, now_signed) {
                (None, Some(_)) => self.add_field(ChangeKind::Signed, page, name.clone()),
                // A signature taken out, swapped, or shown otherwise.
                (Some(_), _) => changed = true,
                (None, None) if is_signature_field(new)? => changed = true,
                (None, None) => self.add_field(ChangeKind::FieldFilled, page, name.clone()),
            }
        }
        if changed {
            self.add_field(ChangeKind::FieldChanged, page, name);
        }
        Ok(())
    }

    /// Whether a signature was swapped for another. What it is over (`/Reference`, `/Data`)
    /// leads to the whole document, so that is compared as written.
    fn signature_differs(
        &mut self,
        old: Option<&PdfObject>,
        new: Option<&PdfObject>,
    ) -> Result<bool> {
        if !same(old, new)? {
            return Ok(true);
        }
        if let Some(new) = new
            && number(new)?.is_some_and(|num| self.changed.contains(&num))
        {
            return Ok(true);
        }
        for (key, a, b) in pairs(old, new)? {
            if key != b"Reference" && self.differs(a.as_ref(), b.as_ref())? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn form(&mut self, old: Option<&PdfObject>, new: Option<&PdfObject>) -> Result<()> {
        for (key, a, b) in pairs(old, new)? {
            match key.as_slice() {
                // Compared through the pages, and `fields_without_page`.
                b"Fields" => {}
                // Drawn from by nothing that is there already.
                b"SigFlags" | b"NeedAppearances" | b"CO" | b"DA" | b"Q" => {}
                b"DR" => self.form_resources(a.as_ref(), b.as_ref())?,
                b"XFA" => {
                    if self.differs(a.as_ref(), b.as_ref())? {
                        self.add(ChangeKind::FieldFilled);
                    }
                }
                _ => {
                    if self.differs(a.as_ref(), b.as_ref())? {
                        self.add(ChangeKind::Other);
                    }
                }
            }
        }
        Ok(())
    }

    /// Fonts may be added for new values; those that were there must stay as they were.
    fn form_resources(&mut self, old: Option<&PdfObject>, new: Option<&PdfObject>) -> Result<()> {
        for (_, a, b) in pairs(old, new)? {
            let Some(a) = a else { continue };
            for (_, a, b) in pairs(Some(&a), b.as_ref())? {
                if a.is_some() && self.differs(a.as_ref(), b.as_ref())? {
                    self.add(ChangeKind::Other);
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// The fields no page's list of annotations has, such as an invisible signature's.
    fn fields_without_page(&mut self, on_pages: &HashSet<i32>) -> Result<()> {
        let old = widgets_by_number(self.old)?;
        let new = widgets_by_number(self.new)?;
        for (num, widget) in &new {
            if !on_pages.contains(num) {
                self.widget(None, old.get(num), Some(widget))?;
            }
        }
        for (num, widget) in &old {
            if !on_pages.contains(num) && !new.contains_key(num) {
                self.widget(None, Some(widget), None)?;
            }
        }
        Ok(())
    }
}

fn items(array: Option<&PdfObject>) -> Result<Vec<PdfObject>> {
    match array {
        Some(a) => objects::array_items(a),
        None => Ok(Vec::new()),
    }
}

fn page_numbers(doc: &PdfDocument) -> Result<Vec<i32>> {
    (0..doc.page_count()?)
        .map(|i| {
            let page = doc.find_page(i)?;
            // (A page that is no object of its own can't be told apart: all are 0.)
            Ok(number(&page)?.unwrap_or(0))
        })
        .collect()
}

fn widgets_by_number(doc: &PdfDocument) -> Result<BTreeMap<i32, PdfObject>> {
    let mut out = BTreeMap::new();
    let Some(fields) = forms::acro_form(doc)?.map(|f| f.get_dict("Fields")) else {
        return Ok(out);
    };
    for field in items(fields?.as_ref())? {
        for widget in forms::widgets_of(&field)? {
            if let Some(num) = number(&widget)? {
                out.insert(num, widget);
            }
        }
    }
    Ok(out)
}

fn is_kind(annotation: &PdfObject, kind: &[u8]) -> Result<bool> {
    Ok(annotation.is_dict()? && forms::name_of(annotation, "Subtype")?.as_deref() == Some(kind))
}

fn is_widget(annotation: &PdfObject) -> Result<bool> {
    is_kind(annotation, b"Widget")
}

fn is_signature_field(widget: &PdfObject) -> Result<bool> {
    Ok(forms::kind(widget)? == Some(forms::FieldKind::Signature))
}

/// The signature a widget's field holds.
fn signature_value(widget: &PdfObject) -> Result<Option<PdfObject>> {
    if !is_signature_field(widget)? {
        return Ok(None);
    }
    Ok(match widget.get_dict_inheritable("V")? {
        Some(v) if v.is_dict()? && v.get_dict("ByteRange")?.is_some() => Some(v),
        _ => None,
    })
}

fn is_time_stamp(value: &PdfObject) -> Result<bool> {
    Ok(
        forms::name_of(value, "Type")?.as_deref() == Some(b"DocTimeStamp")
            && forms::name_of(value, "SubFilter")?.as_deref() == Some(b"ETSI.RFC3161"),
    )
}

/// Whether a widget's rectangle has no area.
fn shows_nothing(widget: &PdfObject) -> Result<bool> {
    let Some(rect) = widget.get_dict("Rect")? else {
        return Ok(true);
    };
    let sides: Vec<f32> = objects::array_items(&rect)?
        .iter()
        .map(PdfObject::as_float)
        .collect::<std::result::Result<_, _>>()?;
    Ok(matches!(sides[..], [x0, y0, x1, y1] if x0 == x1 || y0 == y1))
}

/// What the signature in `field` (its value `value`) allows after it, on its own.
pub fn limits_of(value: &PdfObject, field: &PdfObject) -> Result<Limits> {
    let mut out = Limits::default();
    let permission = |dict: &PdfObject| -> Result<Option<u8>> {
        Ok(match dict.get_dict("P")? {
            Some(p) if p.is_int()? => u8::try_from(p.as_int()?).ok().filter(|p| *p <= 3),
            _ => None,
        })
    };
    for reference in items(value.get_dict("Reference")?.as_ref())? {
        let Some(params) = reference.get_dict("TransformParams")? else {
            continue;
        };
        match forms::name_of(&reference, "TransformMethod")?.as_deref() {
            // Without `/P`, 2 (ISO 32000-2, table 257).
            Some(b"DocMDP") => out.permission = Some(permission(&params)?.unwrap_or(2).max(1)),
            Some(b"FieldMDP") => out.locked = locked(&params)?,
            _ => {}
        }
    }
    if let Some(lock) = field.get_dict("Lock")? {
        if out.locked == Locked::None {
            out.locked = locked(&lock)?;
        }
        if let Some(p) = permission(&lock)? {
            out.permission = Some(out.permission.map_or(p.max(1), |q| q.min(p.max(1))));
        }
    }
    Ok(out)
}

fn locked(params: &PdfObject) -> Result<Locked> {
    let mut names = Vec::new();
    for name in items(params.get_dict("Fields")?.as_ref())? {
        names.extend(forms::text_of(&name)?);
    }
    Ok(match forms::name_of(params, "Action")?.as_deref() {
        Some(b"All") => Locked::All,
        Some(b"Include") => Locked::These(names),
        Some(b"Exclude") => Locked::AllBut(names),
        _ => Locked::None,
    })
}

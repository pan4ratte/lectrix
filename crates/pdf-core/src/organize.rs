//! Pages that come from nowhere or take the place of the document's own (Organize pages,
//! section 6.7): blank pages, and pages of another file put over some of the document's.
//! Splitting a document works out its parts here ([`split_parts`]); each part is then
//! written as pages are extracted ([`crate::merge::extract`]).

use std::collections::HashSet;

use mupdf::Size;
use mupdf::pdf::{PdfDocument, PdfObject};

use crate::error::{Error, Result};
use crate::merge::{self, BookmarkMode, InsertLabels, InsertOptions, MergeSource};
use crate::objects::array_items;
use crate::outline::{Bookmark, Target};
use crate::pages;

/// The most blank pages one insertion adds.
pub const MAX_BLANK_PAGES: usize = 1000;
/// A page side, in points: the least and the most a PDF page may have (ISO 32000-1,
/// annex C: 3 to 14,400 units).
pub const MIN_SIDE: f32 = 3.0;
pub const MAX_SIDE: f32 = 14_400.0;

/// Checks a blank page's size and how many there are.
pub(crate) fn check_blank(count: usize, width: f32, height: f32) -> Result<()> {
    if count == 0 || count > MAX_BLANK_PAGES {
        return Err(Error::InvalidArgument(format!(
            "from 1 to {MAX_BLANK_PAGES} blank pages can be inserted at once, not {count}"
        )));
    }
    let side = |v: f32| v.is_finite() && (MIN_SIDE..=MAX_SIDE).contains(&v);
    if !side(width) || !side(height) {
        return Err(Error::InvalidArgument(format!(
            "a page can't be {width} by {height} points"
        )));
    }
    Ok(())
}

/// Inserts `count` blank pages of `width` × `height` points before page `at` (the page
/// count appends). They are numbered with the pages before them, and get no bookmark. The
/// caller wraps this in one journal step.
pub fn insert_blank_pages(
    doc: &mut PdfDocument,
    at: usize,
    count: usize,
    width: f32,
    height: f32,
) -> Result<()> {
    check_blank(count, width, height)?;
    let mut blank = PdfDocument::new();
    for _ in 0..count {
        blank.new_page(Size { width, height })?;
    }
    // Through the merge engine, as pages from a file: it joins them to the page tree as one
    // node, and moves the label ranges after them on.
    let source = MergeSource {
        doc: blank,
        name: String::new(),
        picture: true,
    };
    merge::insert_pages(
        doc,
        at,
        &source,
        &[],
        InsertOptions {
            bookmarks: BookmarkMode::Drop,
            labels: InsertLabels::FollowDocument,
        },
    )?;
    Ok(())
}

/// What a page shows, and on what: the keys a replaced page takes from the page that
/// replaces it. Those that can be inherited (`/Resources`, `/MediaBox`, `/CropBox`,
/// `/Rotate`) are written on every page the merge engine copies.
const SHOWN_KEYS: [&str; 11] = [
    "Contents",
    "Resources",
    "MediaBox",
    "CropBox",
    "BleedBox",
    "TrimBox",
    "ArtBox",
    "Rotate",
    "UserUnit",
    "Group",
    "Thumb",
];

/// What replacing pages did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplaceReport {
    pub pages: usize,
    /// Annotations of the new pages that came with them (links and form fields don't).
    pub annotations: usize,
}

/// Puts pages `with` of `source` (0-based, one for each, in order) over the document's
/// `pages`, as Acrobat's Replace Pages does: each page keeps its place, its object (so the
/// bookmarks, links and named destinations that lead to it still do), its label and its
/// own annotations, and takes the content, resources, boxes and rotation of its new page.
/// The new page's comments come along; its links and form fields don't. The caller wraps
/// this in one journal step.
pub fn replace_pages(
    doc: &mut PdfDocument,
    pages: &[usize],
    source: &MergeSource,
    with: &[usize],
) -> Result<ReplaceReport> {
    let count = usize::try_from(doc.page_count()?).unwrap_or(0);
    check_replace(pages, with.len(), count)?;
    let source_count = usize::try_from(source.doc.page_count()?).unwrap_or(0);
    if let Some(&bad) = with.iter().find(|&&p| p >= source_count) {
        return Err(Error::PageOutOfRange(bad));
    }
    // The new pages are copied after the last page first, with what the engine carries
    // (their annotations and resources made the document's own), then emptied into the
    // pages they replace and deleted.
    merge::insert_pages(
        doc,
        count,
        source,
        with,
        InsertOptions {
            bookmarks: BookmarkMode::Drop,
            labels: InsertLabels::FollowDocument,
        },
    )?;
    let mut report = ReplaceReport {
        pages: pages.len(),
        annotations: 0,
    };
    for (i, &page) in pages.iter().enumerate() {
        let new = doc.find_page(page_no(count + i)?)?;
        let mut old = doc.find_page(page_no(page)?)?;
        for key in SHOWN_KEYS {
            // What can be inherited is written on the page: the old page's place in the
            // tree may give it other values than the new page's had.
            let value = match key {
                "Resources" | "MediaBox" | "CropBox" | "Rotate" => {
                    match new.get_dict_inheritable(key)? {
                        Some(value) => Some(value),
                        None if key == "Rotate" => Some(PdfObject::new_int(0)?),
                        None if key == "Resources" => Some(doc.new_dict()?),
                        None if key == "CropBox" => new.get_dict_inheritable("MediaBox")?,
                        None => None,
                    }
                }
                _ => new.get_dict(key)?,
            };
            match value {
                Some(value) if value.is_indirect()? => old.dict_put(key, value)?,
                // (A direct object is copied: one object in two pages would be journalled
                // as the first's.)
                Some(value) => old.dict_put(key, value.try_clone()?)?,
                None => old.dict_delete(key)?,
            }
        }
        // The page's marked content was the old content's.
        old.dict_delete("StructParents")?;
        report.annotations += move_comments(doc, &new, &mut old)?;
    }
    let added: Vec<usize> = (count..count + pages.len()).collect();
    pages::delete_pages(doc, &added)?;
    Ok(report)
}

/// Checks the pages to replace: some, each once, in the document, and as many as the
/// pages that replace them.
pub(crate) fn check_replace(pages: &[usize], with: usize, count: usize) -> Result<()> {
    if pages.is_empty() {
        return Err(Error::InvalidArgument("no pages were picked".into()));
    }
    if let Some(&bad) = pages.iter().find(|&&p| p >= count) {
        return Err(Error::PageOutOfRange(bad));
    }
    if pages.iter().collect::<HashSet<_>>().len() != pages.len() {
        return Err(Error::InvalidArgument("a page is listed twice".into()));
    }
    if with != pages.len() {
        return Err(Error::InvalidArgument(format!(
            "{} pages can't be replaced by {with}",
            pages.len()
        )));
    }
    Ok(())
}

/// Moves the annotations of page `from` but its links and widgets to page `to`, after
/// those it has, and returns how many. Popups go with the annotations they belong to.
fn move_comments(doc: &PdfDocument, from: &PdfObject, to: &mut PdfObject) -> Result<usize> {
    let Some(annots) = from.get_dict("Annots")? else {
        return Ok(0);
    };
    let mut stay = doc.new_array()?;
    let mut moved = Vec::new();
    for annot in array_items(&annots)? {
        let subtype = match annot.get_dict("Subtype")? {
            Some(s) if s.is_name()? => s.as_name()?,
            _ => Vec::new(),
        };
        if subtype == b"Link" || subtype == b"Widget" || !annot.is_indirect()? {
            stay.array_push(annot)?;
        } else {
            moved.push(annot);
        }
    }
    if moved.is_empty() {
        return Ok(0);
    }
    let mut list = crate::objects::child_array(doc, to, "Annots")?;
    for mut annot in moved.iter().cloned() {
        annot.dict_put("P", to.clone())?;
        list.array_push(annot)?;
    }
    let mut from = from.clone();
    from.dict_put("Annots", stay)?;
    Ok(moved.len())
}

fn page_no(page: usize) -> Result<i32> {
    i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))
}

/// How a document is split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitBy {
    /// A part every `n` pages.
    PageCount(usize),
    /// A part for each top-level bookmark, from its page to the next one's.
    TopBookmarks,
    /// A part from each of these pages (0-based) to the next one.
    AtPages(Vec<usize>),
}

/// One part of a split: its pages, in order, and the title of the bookmark it starts at
/// when it is split by bookmarks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitPart {
    pub pages: Vec<usize>,
    pub title: Option<String>,
}

/// The parts `by` makes of a document of `count` pages with the top-level bookmarks
/// `outline`: every page in one of them, in order. Pages before the first bookmark (or
/// the first page given) make a part of their own; bookmarks that lead to the same page,
/// or to no page, start no part. A split into a single part is refused.
pub fn split_parts(count: usize, by: &SplitBy, outline: &[Bookmark]) -> Result<Vec<SplitPart>> {
    if count == 0 {
        return Err(Error::InvalidArgument("the document has no pages".into()));
    }
    let mut starts: Vec<(usize, Option<String>)> = match by {
        SplitBy::PageCount(0) => {
            return Err(Error::InvalidArgument(
                "a part needs at least one page".into(),
            ));
        }
        SplitBy::PageCount(n) => (0..count).step_by(*n).map(|p| (p, None)).collect(),
        SplitBy::TopBookmarks => {
            let mut starts: Vec<(usize, Option<String>)> = Vec::new();
            let mut by_page: Vec<(usize, String)> = outline
                .iter()
                .filter_map(|b| match b.target {
                    Target::Page { page, .. } if page < count => Some((page, b.title.clone())),
                    _ => None,
                })
                .collect();
            // In page order; of several on one page, the first in the outline.
            by_page.sort_by_key(|(page, _)| *page);
            for (page, title) in by_page {
                if starts.last().is_none_or(|(p, _)| *p != page) {
                    starts.push((page, Some(title)));
                }
            }
            starts
        }
        SplitBy::AtPages(pages) => {
            if let Some(&bad) = pages.iter().find(|&&p| p >= count) {
                return Err(Error::PageOutOfRange(bad));
            }
            let mut pages = pages.clone();
            pages.sort_unstable();
            pages.dedup();
            pages.into_iter().map(|p| (p, None)).collect()
        }
    };
    if starts.first().is_none_or(|(p, _)| *p != 0) {
        starts.insert(0, (0, None));
    }
    if starts.len() < 2 {
        return Err(Error::InvalidArgument(
            "the document would be split into a single part".into(),
        ));
    }
    let ends: Vec<usize> = starts
        .iter()
        .skip(1)
        .map(|(p, _)| *p)
        .chain([count])
        .collect();
    Ok(starts
        .into_iter()
        .zip(ends)
        .map(|((start, title), end)| SplitPart {
            pages: (start..end).collect(),
            title,
        })
        .collect())
}

/// A file name for a part (without its folder or `.pdf`): "report - part 2", or the
/// bookmark's title made into a name Windows, macOS and Linux all take ("report - Chapter
/// 3"). Characters a file name can't have become spaces, and a long title is cut short.
pub fn part_name(stem: &str, index: usize, title: Option<&str>) -> String {
    let fallback = || format!("{stem} - part {}", index + 1);
    let Some(title) = title else {
        return fallback();
    };
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let mut name = words.join(" ");
    // Windows takes no name ending in a dot or a space.
    while name.ends_with('.') {
        name.pop();
    }
    const LONGEST: usize = 80;
    if name.chars().count() > LONGEST {
        name = name
            .chars()
            .take(LONGEST)
            .collect::<String>()
            .trim_end()
            .to_owned();
    }
    if name.is_empty() {
        return fallback();
    }
    format!("{stem} - {name}")
}

/// The part of a split by size that starts at page `start` of `count`: the most pages
/// from there whose file is at most `limit` bytes, as [`fit_part`] finds them.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted<T> {
    /// The page after the part's last.
    pub end: usize,
    /// The size of its file, in bytes.
    pub size: u64,
    /// What the probe made of those pages (the file itself).
    pub value: T,
    /// The part is one page whose file is larger than `limit` (Acrobat, too, puts such a
    /// page in a file of its own).
    pub over: bool,
}

/// Finds how many pages from `start` make a file of at most `limit` bytes. `probe` makes
/// the file of a range of pages and says its size; a file is taken to grow with its
/// pages. It is tried first with `guess` pages (the last part's, or the document's size
/// spread over its pages), then on as the sizes found so far suggest: past the last that
/// fit, or between that and the first too large, narrowing by at least a quarter each
/// time. Each part takes a few probes, not one for each page.
pub fn fit_part<T>(
    start: usize,
    count: usize,
    limit: u64,
    guess: usize,
    mut probe: impl FnMut(std::ops::Range<usize>) -> Result<(u64, T)>,
) -> Result<Fitted<T>> {
    if start >= count {
        return Err(Error::PageOutOfRange(start));
    }
    // The most pages known to fit, and the fewest known not to.
    let mut good: Option<Fitted<T>> = None;
    let mut bad: Option<(usize, u64)> = None;
    let mut end = start.saturating_add(guess.max(1)).min(count);
    loop {
        let (size, value) = probe(start..end)?;
        if size <= limit {
            good = Some(Fitted {
                end,
                size,
                value,
                over: false,
            });
        } else if end == start + 1 {
            return Ok(Fitted {
                end,
                size,
                value,
                over: true,
            });
        } else {
            bad = Some((end, size));
        }
        let (lo, lo_size) = good.as_ref().map_or((start, 0), |g| (g.end, g.size));
        end = match bad {
            None if lo == count => break,
            None => {
                // All fit so far: as many more as the size of each page so far suggests.
                let each = lo_size as f64 / (lo - start) as f64;
                let pages = (limit as f64 / each.max(1.0)).floor() as usize;
                start.saturating_add(pages).clamp(lo + 1, count)
            }
            Some((hi, _)) if hi - lo <= 1 => break,
            Some((hi, hi_size)) => {
                let share = (limit - lo_size) as f64 / (hi_size - lo_size).max(1) as f64;
                let guessed = lo + (share * (hi - lo) as f64).floor() as usize;
                let quarter = ((hi - lo) / 4).max(1);
                guessed.clamp(lo + quarter, hi - quarter)
            }
        };
    }
    // Every way out of the loop has a part that fits: one is only left once it is known
    // where the next page would be too much, or that no page is left.
    good.ok_or_else(|| Error::InvalidArgument("no part fits".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fits parts of a document whose pages have `sizes` (bytes, plus 1,000 for the file
    /// itself), counting the probes.
    fn fitted_parts(sizes: &[u64], limit: u64) -> (Vec<(usize, bool)>, usize) {
        let mut probes = 0;
        let mut parts = Vec::new();
        let (mut start, mut guess) = (0, 1);
        while start < sizes.len() {
            let fitted = fit_part(start, sizes.len(), limit, guess, |range| {
                probes += 1;
                Ok((1_000 + sizes[range].iter().sum::<u64>(), ()))
            })
            .unwrap();
            parts.push((fitted.end, fitted.over));
            guess = fitted.end - start;
            start = fitted.end;
        }
        (parts, probes)
    }

    #[test]
    fn parts_by_size_take_the_most_pages_that_fit() {
        let sizes = vec![10_000; 100];
        let (parts, probes) = fitted_parts(&sizes, 51_000);
        assert_eq!(
            parts.iter().map(|p| p.0).collect::<Vec<_>>(),
            [
                5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 100
            ]
        );
        assert!(probes <= 3 * parts.len(), "{probes} probes");

        // Pages of every size: each part is the longest that fits.
        let sizes: Vec<u64> = (0..300).map(|i| 1_000 + (i * 7_919 % 50) * 1_000).collect();
        let limit = 200_000;
        let (parts, probes) = fitted_parts(&sizes, limit);
        let mut start = 0;
        for &(end, over) in &parts {
            assert!(!over);
            let size = |end: usize| 1_000 + sizes[start..end].iter().sum::<u64>();
            assert!(size(end) <= limit);
            if end < sizes.len() {
                assert!(
                    size(end + 1) > limit,
                    "part {start}..{end} could take one more"
                );
            }
            start = end;
        }
        assert!(
            probes <= 6 * parts.len(),
            "{probes} probes for {} parts",
            parts.len()
        );
    }

    #[test]
    fn a_page_larger_than_the_limit_comes_alone() {
        let (parts, _) = fitted_parts(&[5_000, 90_000, 5_000, 5_000], 20_000);
        assert_eq!(parts, [(1, false), (2, true), (4, false)]);
    }

    fn bookmark(title: &str, page: Option<usize>) -> Bookmark {
        Bookmark {
            id: 0,
            title: title.into(),
            open: false,
            target: match page {
                Some(page) => Target::Page {
                    page,
                    x: None,
                    y: None,
                    named: None,
                },
                None => Target::None,
            },
            bold: false,
            italic: false,
            color: None,
            children: Vec::new(),
        }
    }

    fn ranges(parts: &[SplitPart]) -> Vec<(usize, usize)> {
        parts
            .iter()
            .map(|p| (p.pages[0], p.pages[p.pages.len() - 1]))
            .collect()
    }

    #[test]
    fn splits_every_n_pages() {
        let parts = split_parts(7, &SplitBy::PageCount(3), &[]).unwrap();
        assert_eq!(ranges(&parts), [(0, 2), (3, 5), (6, 6)]);
        assert!(split_parts(3, &SplitBy::PageCount(3), &[]).is_err());
        assert!(split_parts(3, &SplitBy::PageCount(0), &[]).is_err());
    }

    #[test]
    fn splits_at_top_level_bookmarks() {
        let outline = [
            bookmark("Two", Some(2)),
            bookmark("Nowhere", None),
            bookmark("Five", Some(5)),
            bookmark("Five again", Some(5)),
            bookmark("Zero", Some(0)),
        ];
        let parts = split_parts(8, &SplitBy::TopBookmarks, &outline).unwrap();
        assert_eq!(ranges(&parts), [(0, 1), (2, 4), (5, 7)]);
        let titles: Vec<_> = parts.iter().map(|p| p.title.as_deref()).collect();
        assert_eq!(titles, [Some("Zero"), Some("Two"), Some("Five")]);
        // Pages before the first bookmark are a part without a title.
        let parts = split_parts(8, &SplitBy::TopBookmarks, &outline[..1]).unwrap();
        assert_eq!(ranges(&parts), [(0, 1), (2, 7)]);
        assert_eq!(parts[0].title, None);
        assert!(split_parts(8, &SplitBy::TopBookmarks, &[]).is_err());
    }

    #[test]
    fn splits_at_pages_given() {
        let parts = split_parts(6, &SplitBy::AtPages(vec![4, 2, 2, 0]), &[]).unwrap();
        assert_eq!(ranges(&parts), [(0, 1), (2, 3), (4, 5)]);
        assert!(split_parts(6, &SplitBy::AtPages(vec![6]), &[]).is_err());
        assert!(split_parts(6, &SplitBy::AtPages(vec![0]), &[]).is_err());
    }

    #[test]
    fn names_parts() {
        assert_eq!(part_name("report", 1, None), "report - part 2");
        assert_eq!(
            part_name("report", 0, Some(" Chapter 1: What/why? ")),
            "report - Chapter 1 What why"
        );
        assert_eq!(part_name("report", 2, Some("...")), "report - part 3");
        assert_eq!(part_name("a", 0, Some("End.")), "a - End");
        assert_eq!(part_name("a", 0, Some(&"x".repeat(200))).len(), 4 + 80);
    }

    #[test]
    fn checks_blank_pages_and_replacements() {
        assert!(check_blank(1, 595.0, 842.0).is_ok());
        assert!(check_blank(0, 595.0, 842.0).is_err());
        assert!(check_blank(1, 2.0, 842.0).is_err());
        assert!(check_blank(1, f32::NAN, 842.0).is_err());
        assert!(check_replace(&[0, 2], 2, 3).is_ok());
        assert!(check_replace(&[0, 0], 2, 3).is_err());
        assert!(check_replace(&[3], 1, 3).is_err());
        assert!(check_replace(&[0, 1], 1, 3).is_err());
        assert!(check_replace(&[], 0, 3).is_err());
    }
}

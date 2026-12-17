//! The page-image protocol:
//! `lectrix://page/{docId}/{pageIndex}?scale={s}&rev={r}[&tile={x},{y},{w},{h}][&hide={n},{n}...][&layer={l}][&fmt=png][&warm=1]`,
//! and previews of recent files: `lectrix://recent/{index}?w={px}&opened={ms}`.
//!
//! On Windows (WebView2) the same URL is served as `http://lectrix.localhost/page/...`. The
//! revision is part of the URL, so a URL always means the same pixels. `hide` names the
//! annotations to leave out, by object number (0: those that are not indirect objects): the
//! ones the annotation list filters out while it shows.
//!
//! `layer` asks for part of the page, for visual adjustments that leave the annotations
//! out (section 6.1): `content` is the page without its annotations, `annots` its
//! annotations alone on a transparent image, and `annots-dark` the same for an inverted
//! page (`render::annotation_layer`). `print` and `print-content` are the page as it prints,
//! with or without its annotations, for the Print dialog's preview (section 6.12).
//! `fs-without` is the page without the Fill & Sign items `hide` names (by the object
//! numbers of their XObjects), and `fs-alone` those items alone on a transparent image:
//! items being dragged lifted off the page (section 6.15). Without it, the page as it is.
//!
//! Without `fmt`, the response is raw RGBA (`application/octet-stream`, 4 bytes per pixel,
//! size in the `X-Lectrix-Width` and `X-Lectrix-Height` headers; straight alpha, opaque
//! but for an annotation layer). `fmt=png` returns the same cached pixels as PNG, which the
//! app uses by default because it reaches the screen about three times faster through
//! WebView2 (ADR 0004).
//!
//! `warm=1` renders the image into the cache and answers 204 with no body: the frontend
//! has the pages next to those on screen rendered ahead this way, so that they are there
//! when they are scrolled to (a scanned page takes a quarter of a second to render).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Instant, SystemTime};

use pdf_core::render::{ImageCache, ImageKey, Layer, Part, PixelRect, RgbaImage, TILE_SIZE};
use pdf_core::session::Session;
use tauri::http::{Request, Response, StatusCode, header};

use crate::AppState;

type Body = Cow<'static, [u8]>;
type Failure = (StatusCode, &'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Rgba,
    Png,
}

#[derive(Debug, Clone, PartialEq)]
struct PageRequest {
    doc: u32,
    page: usize,
    scale: f32,
    revision: u64,
    tile: Option<PixelRect>,
    /// Object numbers of the annotations to leave out, sorted, without repeats.
    hidden: Vec<u32>,
    layer: Layer,
    format: Format,
    /// Render the image and keep it, and send nothing: a page rendered ahead.
    warm: bool,
}

/// The most annotations one request may hide. The frontend asks for a page with more of
/// them filtered out as it is, with all of them (`MAX_HIDDEN` in `src/lib/ipc/index.ts`).
const MAX_HIDDEN: usize = 1024;

fn parse(path: &str, query: Option<&str>) -> Result<PageRequest, Failure> {
    let mut segments = path.trim_matches('/').split('/');
    let (Some("page"), Some(doc), Some(page), None) = (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) else {
        return Err((StatusCode::NOT_FOUND, "unknown resource"));
    };
    let mut request = PageRequest {
        doc: doc
            .parse()
            .map_err(|_| (StatusCode::BAD_REQUEST, "bad document id"))?,
        page: page
            .parse()
            .map_err(|_| (StatusCode::BAD_REQUEST, "bad page index"))?,
        scale: 1.0,
        revision: 0,
        tile: None,
        hidden: Vec::new(),
        layer: Layer::Page,
        format: Format::Rgba,
        warm: false,
    };
    for pair in query.unwrap_or("").split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "scale" => {
                request.scale = value
                    .parse()
                    .ok()
                    .filter(|s: &f32| {
                        s.is_finite() && *s > 0.0 && *s <= pdf_core::render::MAX_SCALE
                    })
                    .ok_or((StatusCode::BAD_REQUEST, "bad scale"))?;
            }
            "rev" => {
                request.revision = value
                    .parse()
                    .map_err(|_| (StatusCode::BAD_REQUEST, "bad revision"))?;
            }
            "tile" => {
                let parts: Vec<u32> = value
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| (StatusCode::BAD_REQUEST, "bad tile"))?;
                let [x, y, width, height] = parts[..] else {
                    return Err((StatusCode::BAD_REQUEST, "bad tile"));
                };
                if width == 0 || height == 0 || width > TILE_SIZE || height > TILE_SIZE {
                    return Err((StatusCode::BAD_REQUEST, "bad tile size"));
                }
                request.tile = Some(PixelRect {
                    x,
                    y,
                    width,
                    height,
                });
            }
            "hide" => {
                let mut hidden: Vec<u32> = value
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| (StatusCode::BAD_REQUEST, "bad hidden annotations"))?;
                if hidden.len() > MAX_HIDDEN {
                    return Err((StatusCode::BAD_REQUEST, "too many hidden annotations"));
                }
                hidden.sort_unstable();
                hidden.dedup();
                request.hidden = hidden;
            }
            "layer" => {
                request.layer = match value {
                    "content" => Layer::Content,
                    "annots" => Layer::Annotations,
                    "annots-dark" => Layer::DarkAnnotations,
                    "print" => Layer::Print,
                    "print-content" => Layer::PrintContent,
                    "fs-without" => Layer::WithoutFillSign,
                    "fs-alone" => Layer::FillSignAlone,
                    _ => return Err((StatusCode::BAD_REQUEST, "bad layer")),
                };
            }
            "fmt" => {
                request.format = match value {
                    "png" => Format::Png,
                    "rgba" => Format::Rgba,
                    _ => return Err((StatusCode::BAD_REQUEST, "bad format")),
                };
            }
            "warm" => request.warm = value == "1",
            _ => {}
        }
    }
    Ok(request)
}

/// How many pages (at a scale) [`Renders`] remembers as rendered lately.
const DECODED_PAGES: usize = 64;

/// Keeps an image from being rendered twice at once, and a page's images from being
/// decoded twice at once.
///
/// - A request for an image that is being rendered waits for that render and takes its
///   result from the cache: a page that is shown while it is rendered ahead (`warm=1`).
/// - The first tile of a page at a scale renders alone. It decodes the page's images,
///   which MuPDF then keeps, and the page's other tiles draw from those. Tiles started
///   together each decoded them: three tiles of a scanned page took 380 ms, against
///   180 ms this way.
#[derive(Default)]
pub struct Renders {
    state: Mutex<RendersState>,
    changed: Condvar,
}

#[derive(Default)]
struct RendersState {
    /// Images being rendered.
    images: HashSet<ImageKey>,
    /// Pages whose first tile is being rendered, by the key of their whole image.
    first_tiles: HashSet<ImageKey>,
    /// Pages rendered lately, whole or a tile, by the key of their whole image; oldest
    /// first. MuPDF may have dropped a page's decoded images since: its tiles then decode
    /// them again, as they did before.
    decoded: VecDeque<ImageKey>,
}

enum Begin<'a, T> {
    /// The image was there already, or another request rendered it meanwhile.
    Cached(T),
    Render(Turn<'a>),
}

/// The turn to render one image, which ends when this is dropped.
struct Turn<'a> {
    renders: &'a Renders,
    key: ImageKey,
    first_tile: bool,
    rendered: bool,
}

impl Renders {
    fn lock(&self) -> std::sync::MutexGuard<'_, RendersState> {
        // The sets are consistent before anything here can panic.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Waits for the turn to render `key`. `cached` is asked first and after every wait:
    /// once it has the image, there is nothing to render.
    fn begin<T>(&self, key: ImageKey, cached: impl Fn() -> Option<T>) -> Begin<'_, T> {
        let page = ImageKey { tile: None, ..key };
        let mut state = self.lock();
        loop {
            if let Some(found) = cached() {
                return Begin::Cached(found);
            }
            let waits = state.images.contains(&key)
                || (key.tile.is_some() && state.first_tiles.contains(&page));
            if !waits {
                break;
            }
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.images.insert(key);
        let first_tile = key.tile.is_some() && !state.decoded.contains(&page);
        if first_tile {
            state.first_tiles.insert(page);
        }
        Begin::Render(Turn {
            renders: self,
            key,
            first_tile,
            rendered: false,
        })
    }
}

impl Turn<'_> {
    /// The image was rendered (and is in the cache, for those waiting for it).
    fn rendered(&mut self) {
        self.rendered = true;
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let page = ImageKey {
            tile: None,
            ..self.key
        };
        let mut state = self.renders.lock();
        state.images.remove(&self.key);
        if self.first_tile {
            state.first_tiles.remove(&page);
        }
        if self.rendered && !state.decoded.contains(&page) {
            if state.decoded.len() >= DECODED_PAGES {
                state.decoded.pop_front();
            }
            state.decoded.push_back(page);
        }
        drop(state);
        self.renders.changed.notify_all();
    }
}

/// Limits how many pages render at once. Rendering is CPU-bound; more parallel renders
/// than cores only add latency to the page the user is looking at.
pub struct RenderGate {
    free: Mutex<usize>,
    available: Condvar,
}

impl RenderGate {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        RenderGate {
            free: Mutex::new(cores.saturating_sub(1).clamp(2, 4)),
            available: Condvar::new(),
        }
    }

    fn run<T>(&self, f: impl FnOnce() -> T) -> T {
        {
            let mut free = self.free.lock().unwrap_or_else(|e| e.into_inner());
            while *free == 0 {
                free = self.available.wait(free).unwrap_or_else(|e| e.into_inner());
            }
            *free -= 1;
        }
        let result = f();
        *self.free.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        self.available.notify_one();
        result
    }
}

pub fn handle(state: &AppState, request: &Request<Vec<u8>>) -> Response<Body> {
    match serve(state, request) {
        Ok(response) => response,
        Err((status, message)) => error_response(status, message),
    }
}

fn serve(state: &AppState, request: &Request<Vec<u8>>) -> Result<Response<Body>, Failure> {
    let uri = request.uri();
    if uri.path().starts_with("/recent/") {
        return serve_preview(state, parse_preview(uri.path(), uri.query())?);
    }
    if uri.path().starts_with("/compress/") {
        return serve_compressed(state, parse_compressed(uri.path(), uri.query())?);
    }
    if let Some(token) = uri.path().strip_prefix("/export/") {
        return serve_export_preview(state, token);
    }
    if let Some(rest) = uri.path().strip_prefix("/embedded/") {
        return serve_embedded_thumbnail(state, rest);
    }
    let req = parse(uri.path(), uri.query())?;
    let session = state
        .documents
        .session(req.doc)
        .map_err(|_| (StatusCode::NOT_FOUND, "document not open"))?;
    let t0 = Instant::now();

    let key = ImageKey {
        doc: req.doc,
        page: req.page,
        revision: req.revision,
        scale_milli: ImageKey::scale_milli(req.scale),
        tile: req.tile,
        // The content has no annotations to hide, and printing hides none.
        hidden: if matches!(
            req.layer,
            Layer::Content | Layer::Print | Layer::PrintContent
        ) {
            0
        } else {
            ImageKey::hidden(&req.hidden)
        },
        layer: req.layer,
    };
    let (image, cached) = match state.renders.begin(key, || state.image_cache.get(&key)) {
        Begin::Cached(image) => (image, true),
        Begin::Render(mut turn) => {
            let (image, revision) = match req.layer {
                Layer::Page => state
                    .render_gate
                    .run(|| session.render_rgba(req.page, req.scale, req.tile, &req.hidden))
                    .map_err(|e| render_failed(&req, e))?,
                Layer::Content => state
                    .render_gate
                    .run(|| session.render_part(req.page, req.scale, req.tile, &[], Part::Content))
                    .map_err(|e| render_failed(&req, e))?,
                Layer::Annotations | Layer::DarkAnnotations => {
                    annotation_layer(state, &session, &req, key)?
                }
                Layer::WithoutFillSign | Layer::FillSignAlone => {
                    let part = if req.layer == Layer::FillSignAlone {
                        Part::FillSignAlone
                    } else {
                        Part::WithoutFillSign
                    };
                    state
                        .render_gate
                        .run(|| {
                            session.render_part(req.page, req.scale, req.tile, &req.hidden, part)
                        })
                        .map_err(|e| render_failed(&req, e))?
                }
                Layer::Print | Layer::PrintContent => {
                    let annotations = req.layer == Layer::Print;
                    state
                        .render_gate
                        .run(|| {
                            session.render_part(
                                req.page,
                                req.scale,
                                req.tile,
                                &[],
                                Part::Print { annotations },
                            )
                        })
                        .map_err(|e| render_failed(&req, e))?
                }
            };
            let image = Arc::new(image);
            // Key by the revision actually rendered: if the document changed after the
            // request was made, these pixels belong to the newer revision.
            insert(&state.image_cache, ImageKey { revision, ..key }, &image);
            turn.rendered();
            (image, false)
        }
    };
    let render_ms = t0.elapsed().as_secs_f64() * 1000.0;
    if req.warm {
        let timing = format!("render={render_ms:.2};cached={}", u8::from(cached));
        return headers(
            StatusCode::NO_CONTENT,
            image.width,
            image.height,
            req.revision,
            &timing,
        )
        .body(Cow::Borrowed(&[][..]))
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "response failed"));
    }
    let (content_type, body, encode_ms) = match req.format {
        Format::Rgba => ("application/octet-stream", image.data.clone(), 0.0),
        Format::Png => {
            let t1 = Instant::now();
            let png =
                pdf_core::render::encode_rgba_png(&image).map_err(|e| render_failed(&req, e))?;
            ("image/png", png, t1.elapsed().as_secs_f64() * 1000.0)
        }
    };
    let timing = format!(
        "render={render_ms:.2};encode={encode_ms:.2};cached={}",
        u8::from(cached)
    );
    respond(
        content_type,
        image.width,
        image.height,
        req.revision,
        &timing,
        body,
    )
}

/// The annotation layer `key` names, and the revision it shows. It is drawn over the
/// page's content at the same scale and region, which the frontend asks for too (to show
/// under it): that is taken from the image cache, or rendered and kept there.
fn annotation_layer(
    state: &AppState,
    session: &Session,
    req: &PageRequest,
    key: ImageKey,
) -> Result<(RgbaImage, u64), Failure> {
    let lists = session
        .annotation_lists(req.page, &req.hidden)
        .map_err(|e| render_failed(req, e))?;
    let content_key = ImageKey {
        revision: lists.revision,
        hidden: 0,
        layer: Layer::Content,
        ..key
    };
    let content = match state
        .renders
        .begin(content_key, || state.image_cache.get(&content_key))
    {
        Begin::Cached(image) => image,
        Begin::Render(mut turn) => {
            let image = state
                .render_gate
                .run(|| pdf_core::render::render_rgba(&lists.content, req.scale, req.tile))
                .map_err(|e| render_failed(req, e))?;
            let image = Arc::new(image);
            insert(&state.image_cache, content_key, &image);
            turn.rendered();
            image
        }
    };
    let dark = req.layer == Layer::DarkAnnotations;
    let layer = state
        .render_gate
        .run(|| {
            pdf_core::render::annotation_layer(
                &content,
                &lists.highlights,
                &lists.others,
                req.scale,
                req.tile,
                dark,
            )
        })
        .map_err(|e| render_failed(req, e))?;
    Ok((layer, lists.revision))
}

/// A preview of a recent file: the entry at `index` in the recent list, which must still
/// be the one opened at `opened` (ms since the Unix epoch), so a URL never shows another
/// file after the list changes. The webview names no path (section 2, security).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PreviewRequest {
    index: usize,
    width: u32,
    opened: u64,
}

fn parse_preview(path: &str, query: Option<&str>) -> Result<PreviewRequest, Failure> {
    let mut segments = path.trim_matches('/').split('/');
    let (Some("recent"), Some(index), None) = (segments.next(), segments.next(), segments.next())
    else {
        return Err((StatusCode::NOT_FOUND, "unknown resource"));
    };
    let index = index
        .parse()
        .map_err(|_| (StatusCode::BAD_REQUEST, "bad recent index"))?;
    let (mut width, mut opened) = (None, None);
    for pair in query.unwrap_or("").split('&') {
        match pair.split_once('=') {
            Some(("w", v)) => width = v.parse().ok().filter(|w| (1..=2 * TILE_SIZE).contains(w)),
            Some(("opened", v)) => opened = v.parse().ok(),
            _ => {}
        }
    }
    Ok(PreviewRequest {
        index,
        width: width.ok_or((StatusCode::BAD_REQUEST, "bad preview width"))?,
        opened: opened.ok_or((StatusCode::BAD_REQUEST, "bad opened time"))?,
    })
}

/// How many previews are kept; the recent list holds 20 files, and a screen's pixel ratio
/// can change the width asked for.
const MAX_PREVIEWS: usize = 64;

/// First-page previews of recent files as PNG, keyed by path and width. An entry is used
/// only while the file's size and modification time are the ones it was made from.
#[derive(Default)]
pub struct PreviewCache {
    entries: Mutex<HashMap<(PathBuf, u32), Preview>>,
}

struct Preview {
    stamp: (u64, Option<SystemTime>),
    width: u32,
    height: u32,
    png: Arc<Vec<u8>>,
}

fn serve_preview(state: &AppState, req: PreviewRequest) -> Result<Response<Body>, Failure> {
    let not_found = (StatusCode::NOT_FOUND, "no such recent file");
    let path = {
        let store = state
            .store
            .lock()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "state unavailable"))?;
        let entry = store.recent().get(req.index).ok_or(not_found)?;
        if entry.opened_at.saturating_mul(1000) != req.opened {
            return Err(not_found);
        }
        entry.path.clone()
    };
    let meta = std::fs::metadata(&path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .ok_or(not_found)?;
    let stamp = (meta.len(), meta.modified().ok());
    let key = (path, req.width);
    let cached = state.previews.entries.lock().ok().and_then(|entries| {
        entries
            .get(&key)
            .filter(|p| p.stamp == stamp)
            .map(|p| (p.width, p.height, p.png.clone()))
    });
    let t0 = Instant::now();
    let (width, height, png, was_cached) = match cached {
        Some((w, h, png)) => (w, h, png, true),
        None => {
            let image = state
                .render_gate
                .run(|| pdf_core::render::first_page_preview(&key.0, req.width))
                .map_err(preview_failed)?;
            let png = Arc::new(pdf_core::render::encode_rgba_png(&image).map_err(preview_failed)?);
            if let Ok(mut entries) = state.previews.entries.lock() {
                if entries.len() >= MAX_PREVIEWS {
                    entries.clear();
                }
                entries.insert(
                    key,
                    Preview {
                        stamp,
                        width: image.width,
                        height: image.height,
                        png: png.clone(),
                    },
                );
            }
            (image.width, image.height, png, false)
        }
    };
    let timing = format!(
        "render={:.2};cached={}",
        t0.elapsed().as_secs_f64() * 1000.0,
        u8::from(was_cached)
    );
    respond("image/png", width, height, 0, &timing, png.as_ref().clone())
}

/// A page of Compress's before-and-after preview (section 6.11): of the file waiting under
/// `token` (`after`: of its result), at `scale`. The webview names no path.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CompressedRequest {
    token: u32,
    after: bool,
    page: usize,
    scale: f32,
}

/// The longest side of a preview page, in pixels.
const COMPRESSED_MAX_SIDE: u32 = 6000;

fn parse_compressed(path: &str, query: Option<&str>) -> Result<CompressedRequest, Failure> {
    let mut segments = path.trim_matches('/').split('/');
    let (Some("compress"), Some(token), Some(which), Some(page), None) = (
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
        segments.next(),
    ) else {
        return Err((StatusCode::NOT_FOUND, "unknown resource"));
    };
    let bad = (StatusCode::BAD_REQUEST, "bad compress preview");
    let after = match which {
        "before" => false,
        "after" => true,
        _ => return Err(bad),
    };
    let scale = query
        .unwrap_or("")
        .split('&')
        .find_map(|pair| match pair.split_once('=') {
            Some(("scale", v)) => v.parse::<f32>().ok(),
            _ => None,
        })
        .filter(|s| s.is_finite() && *s > 0.0 && *s <= 8.0)
        .ok_or(bad)?;
    Ok(CompressedRequest {
        token: token.parse().map_err(|_| bad)?,
        after,
        page: page.parse().map_err(|_| bad)?,
        scale,
    })
}

fn serve_compressed(state: &AppState, req: CompressedRequest) -> Result<Response<Body>, Failure> {
    let gone = (StatusCode::NOT_FOUND, "no such compressed file");
    let (original, password) = state.compress.ready(req.token).map_err(|_| gone)?;
    let path = if req.after {
        state.compress.result(req.token).map_err(|_| gone)?.file
    } else {
        original
    };
    let t0 = Instant::now();
    let image = state
        .render_gate
        .run(|| {
            pdf_core::render::page_of_file(
                &path,
                password.as_deref(),
                req.page,
                req.scale,
                COMPRESSED_MAX_SIDE,
            )
        })
        .map_err(|e| {
            crate::applog::warn(format!("compress preview failed: {e:?}"));
            (StatusCode::INTERNAL_SERVER_ERROR, "render failed")
        })?;
    let png = pdf_core::render::encode_rgba_png(&image)
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "encode failed"))?;
    let timing = format!("render={:.2}", t0.elapsed().as_secs_f64() * 1000.0);
    respond("image/png", image.width, image.height, 0, &timing, png)
}

/// A page as it will be exported as an image (section 6.14), made by `export_preview`.
fn serve_export_preview(state: &AppState, token: &str) -> Result<Response<Body>, Failure> {
    let token: u32 = token
        .parse()
        .map_err(|_| (StatusCode::BAD_REQUEST, "bad export preview"))?;
    let (image, media) = state
        .export
        .preview_image(token)
        .ok_or((StatusCode::NOT_FOUND, "no such export preview"))?;
    respond(media, 0, 0, 0, "", image.as_ref().clone())
}

/// The side of an image's thumbnail in the Images in the document dialog, pixels: twice
/// its tile, for screens at 200%.
const EMBEDDED_THUMBNAIL: u32 = 192;

/// An image of a document as a thumbnail (section 6.14), at `{doc}/{num}/{key}`: the key
/// (what tells the image from others) only keeps a thumbnail from being taken for another.
fn serve_embedded_thumbnail(state: &AppState, rest: &str) -> Result<Response<Body>, Failure> {
    let bad = (StatusCode::BAD_REQUEST, "bad image thumbnail");
    let mut parts = rest.split('/');
    let doc: u32 = parts.next().and_then(|p| p.parse().ok()).ok_or(bad)?;
    let num: i32 = parts.next().and_then(|p| p.parse().ok()).ok_or(bad)?;
    let session = state
        .documents
        .session(doc)
        .map_err(|_| (StatusCode::NOT_FOUND, "document not open"))?;
    let png = session
        .image_thumbnail(num, EMBEDDED_THUMBNAIL)
        .map_err(|e| {
            crate::applog::warn(format!("thumbnail of image {num}: {e:?}"));
            (StatusCode::INTERNAL_SERVER_ERROR, "thumbnail failed")
        })?;
    respond("image/png", 0, 0, 0, "", png)
}

/// A file that needs a password or cannot be read has no preview; the start screen shows
/// its icon instead. Only unexpected failures are logged.
fn preview_failed(e: pdf_core::Error) -> Failure {
    match e {
        pdf_core::Error::PasswordRequired => (StatusCode::FORBIDDEN, "needs a password"),
        e => {
            crate::applog::warn(format!("preview of a recent file: {e:?}"));
            (StatusCode::INTERNAL_SERVER_ERROR, "preview failed")
        }
    }
}

fn insert(cache: &ImageCache, key: ImageKey, image: &Arc<RgbaImage>) {
    cache.insert(key, image.clone());
}

fn render_failed(req: &PageRequest, e: pdf_core::Error) -> Failure {
    crate::applog::warn(format!(
        "render doc {} page {} scale {}: {e:?}",
        req.doc, req.page, req.scale
    ));
    match e {
        pdf_core::Error::PageOutOfRange(_) => (StatusCode::NOT_FOUND, "no such page"),
        pdf_core::Error::InvalidArgument(_) => (StatusCode::BAD_REQUEST, "bad request"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "render failed"),
    }
}

fn respond(
    content_type: &str,
    width: u32,
    height: u32,
    revision: u64,
    timing: &str,
    body: Vec<u8>,
) -> Result<Response<Body>, Failure> {
    headers(StatusCode::OK, width, height, revision, timing)
        .header(header::CONTENT_TYPE, content_type)
        .body(Cow::Owned(body))
        .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, "response failed"))
}

/// A response's status and the headers every image response has.
fn headers(
    status: StatusCode,
    width: u32,
    height: u32,
    revision: u64,
    timing: &str,
) -> tauri::http::response::Builder {
    Response::builder()
        .status(status)
        // Rendered pixels are cached in Rust (`ImageCache`) and drawn into canvases; a
        // browser cache would only hold a second copy of every image.
        .header(header::CACHE_CONTROL, "no-store")
        // The app page (tauri.localhost or the dev server) fetches from lectrix.localhost.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "X-Lectrix-Width, X-Lectrix-Height, X-Lectrix-Revision, X-Lectrix-Timing",
        )
        .header("X-Lectrix-Width", width)
        .header("X-Lectrix-Height", height)
        .header("X-Lectrix-Revision", revision)
        .header("X-Lectrix-Timing", timing)
}

fn error_response(status: StatusCode, message: &'static str) -> Response<Body> {
    let mut response = Response::new(Cow::Borrowed(message.as_bytes()));
    *response.status_mut() = status;
    if let Ok(origin) = "*".parse() {
        response
            .headers_mut()
            .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_compress_previews() {
        let r = parse_compressed("/compress/12/after/3", Some("scale=2")).unwrap();
        assert_eq!(
            r,
            CompressedRequest {
                token: 12,
                after: true,
                page: 3,
                scale: 2.0
            }
        );
        assert!(
            !parse_compressed("/compress/12/before/0", Some("scale=1"))
                .unwrap()
                .after
        );
        assert!(parse_compressed("/compress/12/sideways/0", Some("scale=1")).is_err());
        assert!(parse_compressed("/compress/12/after/0", Some("scale=99")).is_err());
        assert!(parse_compressed("/compress/12/after/0", None).is_err());
    }

    #[test]
    fn parses_whole_pages_tiles_and_formats() {
        let r = parse("/page/3/41", Some("scale=1.500&rev=7")).unwrap();
        assert_eq!((r.doc, r.page, r.scale, r.revision), (3, 41, 1.5, 7));
        assert_eq!(r.tile, None);
        assert_eq!(r.format, Format::Rgba);

        let r = parse(
            "/page/1/0",
            Some("scale=4&rev=0&tile=512,1024,512,300&fmt=png"),
        )
        .unwrap();
        assert_eq!(
            r.tile,
            Some(PixelRect {
                x: 512,
                y: 1024,
                width: 512,
                height: 300
            })
        );
        assert_eq!(r.format, Format::Png);
        assert!(r.hidden.is_empty());
        assert_eq!(r.layer, Layer::Page);
        assert!(!r.warm);
        for (value, layer) in [
            ("content", Layer::Content),
            ("annots", Layer::Annotations),
            ("annots-dark", Layer::DarkAnnotations),
            ("print", Layer::Print),
            ("print-content", Layer::PrintContent),
            ("fs-without", Layer::WithoutFillSign),
            ("fs-alone", Layer::FillSignAlone),
        ] {
            let query = format!("scale=1&rev=0&layer={value}&fmt=png");
            assert_eq!(parse("/page/1/0", Some(&query)).unwrap().layer, layer);
        }
        assert!(
            parse("/page/1/0", Some("scale=2&rev=0&fmt=png&warm=1"))
                .unwrap()
                .warm
        );
    }

    fn image_key(page: usize, tile: Option<u32>) -> ImageKey {
        ImageKey {
            doc: 1,
            page,
            revision: 0,
            scale_milli: 8000,
            tile: tile.map(|x| PixelRect {
                x,
                y: 0,
                width: TILE_SIZE,
                height: TILE_SIZE,
            }),
            hidden: 0,
            layer: Layer::Page,
        }
    }

    /// Asks for the turn to render `key` on another thread, and says through `started`
    /// when it has it; the turn ends when `finish` is sent to (and counts as a render).
    fn take_turn(
        renders: &Arc<Renders>,
        cache: &Arc<Mutex<HashSet<ImageKey>>>,
        key: ImageKey,
    ) -> (
        std::sync::mpsc::Receiver<bool>,
        std::sync::mpsc::Sender<()>,
        std::thread::JoinHandle<()>,
    ) {
        let (started_tx, started) = std::sync::mpsc::channel();
        let (finish, finish_rx) = std::sync::mpsc::channel::<()>();
        let (renders, cache) = (renders.clone(), cache.clone());
        let thread = std::thread::spawn(move || {
            let found = || cache.lock().unwrap().contains(&key).then_some(());
            match renders.begin(key, found) {
                Begin::Cached(()) => started_tx.send(false).unwrap(),
                Begin::Render(mut turn) => {
                    started_tx.send(true).unwrap();
                    finish_rx.recv().unwrap();
                    cache.lock().unwrap().insert(key);
                    turn.rendered();
                }
            }
        });
        (started, finish, thread)
    }

    const SOON: std::time::Duration = std::time::Duration::from_millis(100);

    #[test]
    fn an_image_being_rendered_is_waited_for_not_rendered_again() {
        let renders = Arc::new(Renders::default());
        let cache = Arc::new(Mutex::new(HashSet::new()));
        let page = image_key(3, None);
        let (first, finish, a) = take_turn(&renders, &cache, page);
        assert!(first.recv().unwrap(), "the first request renders");
        let (second, _unused, b) = take_turn(&renders, &cache, page);
        assert!(second.recv_timeout(SOON).is_err(), "the second waits");
        // Another page is not held up.
        let (other, finish_other, c) = take_turn(&renders, &cache, image_key(4, None));
        assert!(other.recv().unwrap());
        finish_other.send(()).unwrap();
        finish.send(()).unwrap();
        assert!(
            !second.recv().unwrap(),
            "the second takes the first one's image"
        );
        for thread in [a, b, c] {
            thread.join().unwrap();
        }
    }

    #[test]
    fn a_failed_render_leaves_the_image_to_the_next_request() {
        let renders = Renders::default();
        let key = image_key(0, Some(0));
        match renders.begin(key, || None::<()>) {
            Begin::Render(turn) => drop(turn),
            Begin::Cached(()) => panic!("nothing is cached"),
        }
        // Not rendered: the page's next tile is its first again.
        match renders.begin(image_key(0, Some(512)), || None::<()>) {
            Begin::Render(turn) => assert!(turn.first_tile),
            Begin::Cached(()) => panic!("nothing is cached"),
        }
    }

    #[test]
    fn the_first_tile_of_a_page_renders_alone_and_the_rest_together() {
        let renders = Arc::new(Renders::default());
        let cache = Arc::new(Mutex::new(HashSet::new()));
        let (first, finish_first, a) = take_turn(&renders, &cache, image_key(7, Some(0)));
        assert!(first.recv().unwrap());
        let (second, finish_second, b) = take_turn(&renders, &cache, image_key(7, Some(512)));
        let (third, finish_third, c) = take_turn(&renders, &cache, image_key(7, Some(1024)));
        assert!(
            second.recv_timeout(SOON).is_err(),
            "tiles wait for the first"
        );
        // The page's whole image at another scale (the underlay) does not wait.
        let underlay = ImageKey {
            scale_milli: 2000,
            ..image_key(7, None)
        };
        let (whole, finish_whole, d) = take_turn(&renders, &cache, underlay);
        assert!(whole.recv().unwrap());
        finish_whole.send(()).unwrap();

        finish_first.send(()).unwrap();
        // Both go on, at the same time.
        assert!(second.recv().unwrap());
        assert!(third.recv().unwrap());
        finish_second.send(()).unwrap();
        finish_third.send(()).unwrap();
        for thread in [a, b, c, d] {
            thread.join().unwrap();
        }
        // A later tile of the page starts at once.
        match renders.begin(image_key(7, Some(2048)), || None::<()>) {
            Begin::Render(turn) => assert!(!turn.first_tile),
            Begin::Cached(()) => panic!("nothing is cached"),
        }
    }

    #[test]
    fn parses_the_annotations_to_leave_out() {
        let r = parse("/page/1/0", Some("scale=1&rev=2&hide=41,7,41,0&fmt=png")).unwrap();
        assert_eq!(r.hidden, vec![0, 7, 41]);
        assert!(parse("/page/1/0", Some("hide=")).is_err());
        assert!(parse("/page/1/0", Some("hide=7,x")).is_err());
        assert!(parse("/page/1/0", Some("hide=-1")).is_err());
        let many = (0..=MAX_HIDDEN).map(|n| n.to_string()).collect::<Vec<_>>();
        assert!(parse("/page/1/0", Some(&format!("hide={}", many.join(",")))).is_err());
    }

    #[test]
    fn parses_previews_of_recent_files() {
        let r = parse_preview("/recent/3", Some("w=240&opened=1791315108000")).unwrap();
        assert_eq!(
            r,
            PreviewRequest {
                index: 3,
                width: 240,
                opened: 1_791_315_108_000
            }
        );
        assert!(parse_preview("/recent/x", Some("w=240&opened=1")).is_err());
        assert!(parse_preview("/recent/1/2", Some("w=240&opened=1")).is_err());
        assert!(parse_preview("/recent/1", Some("opened=1")).is_err());
        assert!(parse_preview("/recent/1", Some("w=0&opened=1")).is_err());
        assert!(parse_preview("/recent/1", Some("w=5000&opened=1")).is_err());
        assert!(parse_preview("/recent/1", Some("w=240")).is_err());
    }

    #[test]
    fn rejects_malformed_requests() {
        assert!(parse("/thumb/1/0", None).is_err());
        assert!(parse("/page/x/0", None).is_err());
        assert!(parse("/page/1/0/extra", None).is_err());
        assert!(parse("/page/1/0", Some("scale=0")).is_err());
        assert!(parse("/page/1/0", Some("scale=NaN")).is_err());
        assert!(parse("/page/1/0", Some("scale=1000")).is_err());
        assert!(parse("/page/1/0", Some("tile=0,0,0,10")).is_err());
        assert!(parse("/page/1/0", Some("tile=0,0,4096,10")).is_err());
        assert!(parse("/page/1/0", Some("tile=1,2,3")).is_err());
        assert!(parse("/page/1/0", Some("fmt=jpeg")).is_err());
        assert!(parse("/page/1/0", Some("layer=ink")).is_err());
    }
}

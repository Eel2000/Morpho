//! iOS: `UIDocumentPickerViewController`, shown over the app's view
//! controller, and the files behind the security-scoped URLs it returns.
//! Files are read and written in place, through an `NSFileCoordinator`: it
//! downloads a file that is still in iCloud, and keeps other apps from
//! changing it at the same time.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int, c_void};
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    NSArray, NSData, NSDataBase64DecodingOptions, NSDataBase64EncodingOptions, NSError,
    NSFileCoordinator, NSFileCoordinatorReadingOptions, NSFileCoordinatorWritingOptions, NSString,
    NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions, NSURL,
};
use objc2_ui_kit::{UIDocumentPickerDelegate, UIDocumentPickerViewController};

use crate::host::{Answer, Host, Info, Item, Request};
use crate::{filter, FileError, FileFilter};

pub(crate) struct Platform;

fn other(e: impl std::fmt::Display) -> FileError {
    FileError::Other(e.to_string())
}

/// `NSCocoaErrorDomain`'s file errors, by their code.
fn from_cocoa(e: &NSError) -> FileError {
    let message = e.localizedDescription().to_string();
    match e.code() {
        // NSFileNoSuchFileError, NSFileReadNoSuchFileError.
        4 | 260 => FileError::NotFound(message),
        // NSFileReadNoPermissionError, NSFileWriteNoPermissionError.
        257 | 513 => FileError::Denied(message),
        _ => FileError::Other(message),
    }
}

// --- Access ---

/// The app's access to what the user picked, from the picker's URL. The URL
/// carries it; it lasts until the last item reached through it is dropped.
struct Access {
    url: Retained<NSURL>,
    started: bool,
}

// SAFETY: an NSURL is immutable, and Foundation documents it, and the
// security scope it carries, as usable from any thread.
unsafe impl Send for Access {}
// SAFETY: as above.
unsafe impl Sync for Access {}

impl Access {
    fn start(url: Retained<NSURL>) -> Self {
        // SAFETY: balanced by the call in `drop`. False for a URL that
        // needs no scope (a file in the app's own folder).
        let started = unsafe { url.startAccessingSecurityScopedResource() };
        Access { url, started }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        if self.started {
            // SAFETY: balances the call in `start`.
            unsafe { self.url.stopAccessingSecurityScopedResource() };
        }
    }
}

/// The item at a URL the picker or a bookmark gave.
fn item_at(url: Retained<NSURL>) -> Option<Item> {
    let location = url.path()?.to_string();
    Some(Item {
        location,
        access: Some(Arc::new(Access::start(url))),
    })
}

/// An item inside `folder`, readable as long as the folder is.
fn item_in(folder: &Item, path: &Path) -> Result<Item, FileError> {
    let location = path
        .to_str()
        .ok_or_else(|| other("a name that is not UTF-8"))?;
    Ok(Item {
        location: location.to_string(),
        access: folder.access.clone(),
    })
}

// --- Types ---

unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}

const RTLD_NOW: c_int = 2;

/// `UTType`, loaded if needed: only an app that picks files uses it.
fn uttype() -> Option<&'static AnyClass> {
    AnyClass::get(c"UTType").or_else(|| {
        let path =
            c"/System/Library/Frameworks/UniformTypeIdentifiers.framework/UniformTypeIdentifiers";
        // SAFETY: a NUL-terminated path; loading a system framework runs
        // only Apple's initialisers.
        unsafe { dlopen(path.as_ptr(), RTLD_NOW) };
        AnyClass::get(c"UTType")
    })
}

/// The type called `identifier`, such as `public.image`.
fn type_named(identifier: &str) -> Option<Retained<AnyObject>> {
    let identifier = NSString::from_str(identifier);
    // SAFETY: UTType's class method: an NSString in, a UTType or nil out.
    unsafe { msg_send![uttype()?, typeWithIdentifier: &*identifier] }
}

fn type_of_extension(extension: &str) -> Option<Retained<AnyObject>> {
    let extension = NSString::from_str(extension);
    // SAFETY: as in `type_named`.
    unsafe { msg_send![uttype()?, typeWithFilenameExtension: &*extension] }
}

fn type_of_mime(mime_type: &str) -> Option<Retained<AnyObject>> {
    // UTType has no wildcards, but a type for each family.
    let family = match mime_type {
        "*/*" => "public.item",
        "image/*" => "public.image",
        "video/*" => "public.movie",
        "audio/*" => "public.audio",
        "text/*" => "public.text",
        "font/*" => "public.font",
        // Every file, folders aside: too many rather than too few.
        t if t.ends_with("/*") => "public.data",
        _ => {
            let mime_type = NSString::from_str(mime_type);
            // SAFETY: as in `type_named`.
            return unsafe { msg_send![uttype()?, typeWithMIMEType: &*mime_type] };
        }
    };
    type_named(family)
}

/// The types the picker offers for `filter`.
fn types_of(filter: &FileFilter) -> Vec<Retained<AnyObject>> {
    let mime = filter.mime_types().iter().filter_map(|t| type_of_mime(t));
    let extensions = filter.wanted_extensions().iter();
    let mut types: Vec<_> = mime
        .chain(extensions.filter_map(|e| type_of_extension(e)))
        .collect();
    if types.is_empty() {
        types.extend(type_named("public.item"));
    }
    types
}

/// `name`, with the extension of the type `filter` asks for if it has none.
fn with_extension(name: String, filter: &FileFilter) -> String {
    if filter::extension(&name).is_some() {
        return name;
    }
    let exact = filter.mime_types().iter().find(|t| !t.ends_with('*'));
    let extension: Option<Retained<NSString>> = exact.and_then(|t| type_of_mime(t)).and_then(|t| {
        // SAFETY: UTType's preferredFilenameExtension, an NSString or nil.
        unsafe { msg_send![&*t, preferredFilenameExtension] }
    });
    match extension {
        Some(extension) => format!("{name}.{extension}"),
        None => name,
    }
}

// --- The picker ---

thread_local! {
    /// The delegate of the picker on screen, which holds it weakly.
    static SHOWN: RefCell<Option<Retained<PickerDelegate>>> = const { RefCell::new(None) };
}

struct PickerIvars {
    /// Taken by the first call: the user chose, or closed the picker.
    answer: Cell<Option<Answer>>,
    /// The empty file a save picker exports, in a folder of its own.
    draft: Option<PathBuf>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; no Drop impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PickerIvars]
    struct PickerDelegate;

    // SAFETY: NSObjectProtocol has no requirements.
    unsafe impl NSObjectProtocol for PickerDelegate {}

    // SAFETY: the methods have the signatures the protocol gives them.
    unsafe impl UIDocumentPickerDelegate for PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            self.finish(urls.iter().filter_map(item_at).collect());
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _picker: &UIDocumentPickerViewController) {
            self.finish(Vec::new());
        }
    }
);

impl PickerDelegate {
    fn new(mtm: MainThreadMarker, answer: Answer, draft: Option<PathBuf>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(PickerIvars {
            answer: Cell::new(Some(answer)),
            draft,
        });
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }

    fn finish(&self, items: Vec<Item>) {
        if let Some(answer) = self.ivars().answer.take() {
            let _ = answer.send(Ok(items));
        }
        if let Some(folder) = self.ivars().draft.as_deref().and_then(Path::parent) {
            let _ = fs::remove_dir_all(folder);
        }
        // UIKit still holds the delegate for the length of this call.
        SHOWN.take();
    }
}

/// An empty file called `name`, alone in a new temporary folder: a save
/// picker copies an existing file to where the user says.
fn draft(name: &str) -> Result<PathBuf, FileError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("morpho-save-{}-{id}", std::process::id()));
    fs::create_dir_all(&folder)?;
    let path = folder.join(name);
    File::create(&path)?;
    Ok(path)
}

fn url_of(path: &str) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(path))
}

/// A picker for the files or folders of `types`, opened in place.
fn opening(
    mtm: MainThreadMarker,
    types: Vec<Retained<AnyObject>>,
) -> Retained<UIDocumentPickerViewController> {
    let types = NSArray::from_retained_slice(&types);
    let picker = mtm.alloc::<UIDocumentPickerViewController>();
    // SAFETY: the designated initialiser for opening: an array of UTTypes,
    // which `types` holds, and whether to copy the files.
    unsafe { msg_send![picker, initForOpeningContentTypes: &*types, asCopy: false] }
}

fn show(mtm: MainThreadMarker, request: Request, answer: Answer) {
    let mut empty = None;
    let picker = match request {
        Request::Open { filter, multiple } => {
            let picker = opening(mtm, types_of(&filter));
            picker.setAllowsMultipleSelection(multiple);
            picker
        }
        Request::Folder => opening(mtm, type_named("public.folder").into_iter().collect()),
        Request::Save { name, filter } => {
            let path = match draft(&with_extension(name, &filter)) {
                Ok(path) => path,
                Err(e) => {
                    let _ = answer.send(Err(e));
                    return;
                }
            };
            let urls = NSArray::from_retained_slice(&[url_of(&path.to_string_lossy())]);
            empty = Some(path);
            UIDocumentPickerViewController::initForExportingURLs_asCopy(mtm.alloc(), &urls, true)
        }
    };
    let delegate = PickerDelegate::new(mtm, answer, empty);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let presented = morpho_ios::with_view_controller(|front| {
        front.presentViewController_animated_completion(&picker, true, None);
    });
    // Without a view controller the delegate goes, and with it the answer:
    // the pick is cancelled.
    if presented.is_some() {
        SHOWN.set(Some(delegate));
    }
}

// --- Files ---

/// Calls `work` with the path of `item` once other apps have let go of it,
/// for reading, or for replacing it if `write`.
fn coordinate<T>(
    item: &Item,
    write: bool,
    work: impl Fn(&Path) -> std::io::Result<T>,
) -> Result<T, FileError> {
    let done: Cell<Option<std::io::Result<T>>> = Cell::new(None);
    let accessor = RcBlock::new(|url: NonNull<NSURL>| {
        // SAFETY: the URL the coordinator passes, alive during the call.
        let path = unsafe { url.as_ref() }.path();
        let path = path.map_or_else(|| item.location.clone(), |p| p.to_string());
        done.set(Some(work(Path::new(&path))));
    });
    let coordinator = NSFileCoordinator::new();
    let url = url_of(&item.location);
    let mut error = None;
    if write {
        coordinator.coordinateWritingItemAtURL_options_error_byAccessor(
            &url,
            NSFileCoordinatorWritingOptions::empty(),
            Some(&mut error),
            &accessor,
        );
    } else {
        coordinator.coordinateReadingItemAtURL_options_error_byAccessor(
            &url,
            NSFileCoordinatorReadingOptions::empty(),
            Some(&mut error),
            &accessor,
        );
    }
    drop(accessor);
    // The call is synchronous: the accessor has run, or there is an error.
    match (done.take(), error) {
        (Some(result), _) => Ok(result?),
        (None, Some(e)) => Err(from_cocoa(&e)),
        (None, None) => Err(other("the file coordinator gave no access")),
    }
}

fn info_of(path: &Path) -> Result<Info, FileError> {
    let metadata = fs::metadata(path)?;
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy().into_owned();
    let folder = metadata.is_dir();
    let kind = filter::extension(&name).and_then(|e| type_of_extension(&e));
    let mime_type: Option<Retained<NSString>> = kind.filter(|_| !folder).and_then(|t| {
        // SAFETY: UTType's preferredMIMEType, an NSString or nil.
        unsafe { msg_send![&*t, preferredMIMEType] }
    });
    Ok(Info {
        name,
        size: (!folder).then_some(metadata.len()),
        mime_type: mime_type.map(|m| m.to_string()),
        type_extension: None,
        folder,
    })
}

impl Host for Platform {
    fn pick(&self, request: Request, answer: Answer) {
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = answer.send(Err(other("pickers are shown from the UI thread")));
            return;
        };
        if SHOWN.with_borrow(|shown| shown.is_some()) {
            let _ = answer.send(Err(other("a picker is already on screen")));
            return;
        }
        show(mtm, request, answer);
    }

    /// `UTType`s cover MIME types and extensions.
    fn filters_exactly(&self) -> bool {
        true
    }

    fn describe(&self, item: &Item) -> Result<Info, FileError> {
        info_of(Path::new(&item.location))
    }

    fn open(&self, item: &Item) -> Result<Box<dyn Read + Send>, FileError> {
        let file = coordinate(item, false, |path| File::open(path))?;
        // Reading goes on after this call: the file keeps its access.
        Ok(Box::new(Opened {
            file,
            _item: item.clone(),
        }))
    }

    fn write(&self, item: &Item, bytes: &[u8]) -> Result<(), FileError> {
        coordinate(item, true, |path| fs::write(path, bytes))
    }

    fn list(&self, folder: &Item) -> Result<Vec<(Item, Info)>, FileError> {
        let mut items = Vec::new();
        for entry in fs::read_dir(&folder.location)? {
            let entry = entry?;
            // .DS_Store and the like.
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            // A file deleted since is not an error.
            if let Ok(info) = info_of(&path) {
                items.push((item_in(folder, &path)?, info));
            }
        }
        Ok(items)
    }

    fn create(&self, folder: &Item, name: &str) -> Result<(Item, Info), FileError> {
        let path = Path::new(&folder.location).join(name);
        let item = item_in(folder, &path)?;
        let create = |path: &Path| OpenOptions::new().write(true).create_new(true).open(path);
        match coordinate(&item, true, create) {
            Err(FileError::Exists(_)) => Err(FileError::Exists(name.to_string())),
            Err(e) => Err(e),
            Ok(_) => Ok((item, info_of(&path)?)),
        }
    }

    fn delete(&self, item: &Item) -> Result<(), FileError> {
        coordinate(item, true, |path| fs::remove_file(path))
    }

    /// A bookmark, in Base64.
    fn keep(&self, folder: &Item) -> Result<String, FileError> {
        let url = url_of(&folder.location);
        let bookmark = url
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::empty(),
                None,
                None,
            )
            .map_err(|e| from_cocoa(&e))?;
        let text = bookmark.base64EncodedStringWithOptions(NSDataBase64EncodingOptions::empty());
        Ok(text.to_string())
    }

    fn reopen(&self, kept: &str) -> Result<Option<Item>, FileError> {
        let bookmark = NSData::initWithBase64EncodedString_options(
            NSData::alloc(),
            &NSString::from_str(kept),
            NSDataBase64DecodingOptions::empty(),
        );
        let Some(bookmark) = bookmark else {
            return Err(other("not a string `keep` returned"));
        };
        let mut stale = Bool::NO;
        // SAFETY: `stale` is a BOOL, alive during the call.
        let url = unsafe {
            NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                &bookmark,
                NSURLBookmarkResolutionOptions::WithoutUI,
                None,
                &mut stale,
            )
        };
        let url = url.map_err(|e| from_cocoa(&e))?;
        // A folder in the bin still resolves; one deleted for good may too.
        Ok(item_at(url).filter(|item| Path::new(&item.location).is_dir()))
    }
}

/// An open file, and what keeps it readable.
struct Opened {
    file: File,
    _item: Item,
}

impl Read for Opened {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.file.read(buf)
    }
}

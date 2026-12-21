//! The pickers against a fake platform: a user who answers from a script,
//! and folders kept in memory.

use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::io::{self, Read};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;

use morpho_io::tokio;

use crate::host::{Answer, Host, Info, Item, Request};
use crate::{FileError, FileFilter, Files, FolderEntry, PickedFile, PickedFolder};

/// What the user does with a picker.
enum Does {
    /// Picks these locations.
    Picks(&'static [&'static str]),
    /// Closes it.
    Cancels,
    /// There is no picker on this device.
    Fails,
    /// The picker goes away without an answer.
    Vanishes,
}

struct Entry {
    /// `None` for a folder.
    bytes: Option<Vec<u8>>,
    mime_type: Option<&'static str>,
}

#[derive(Default)]
struct State {
    script: VecDeque<Does>,
    /// What each picker was asked for.
    asked: Vec<Request>,
    /// By path.
    storage: BTreeMap<String, Entry>,
    kept: Vec<String>,
    /// Bytes after which every read fails.
    breaks_after: Option<usize>,
    /// The threads that touched the storage.
    threads: Vec<ThreadId>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

fn missing(location: &str) -> FileError {
    FileError::NotFound(location.to_string())
}

fn item(location: &str) -> Item {
    Item {
        location: location.to_string(),
        access: None,
    }
}

impl Fake {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// The state, for the calls that must not be made on the UI thread.
    fn storage(&self) -> MutexGuard<'_, State> {
        let mut state = self.state();
        state.threads.push(std::thread::current().id());
        state
    }

    fn with(files: &[(&str, &str, &'static str)]) -> Self {
        let fake = Fake::default();
        for (path, contents, mime_type) in files {
            fake.state().storage.insert(
                path.to_string(),
                Entry {
                    bytes: Some(contents.as_bytes().to_vec()),
                    mime_type: (!mime_type.is_empty()).then_some(*mime_type),
                },
            );
        }
        fake
    }

    fn folder(self, path: &str) -> Self {
        let entry = Entry {
            bytes: None,
            mime_type: None,
        };
        self.state().storage.insert(path.to_string(), entry);
        self
    }

    fn user(self, does: Does) -> Self {
        self.state().script.push_back(does);
        self
    }

    fn files(&self) -> Files {
        Files {
            host: Arc::new(self.clone()),
        }
    }
}

fn info(path: &str, entry: &Entry) -> Info {
    Info {
        name: path.rsplit('/').next().unwrap().to_string(),
        size: entry.bytes.as_ref().map(|b| b.len() as u64),
        mime_type: entry.mime_type.map(String::from),
        type_extension: (entry.mime_type == Some("application/pdf")).then(|| "pdf".into()),
        folder: entry.bytes.is_none(),
    }
}

/// Reads up to `left` bytes, then fails, if there is a `left`.
struct Breaking {
    bytes: io::Cursor<Vec<u8>>,
    left: Option<usize>,
}

impl Read for Breaking {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(left) = &mut self.left else {
            return self.bytes.read(buf);
        };
        if *left == 0 {
            return Err(io::Error::other("the network went away"));
        }
        let most = buf.len().min(*left);
        let n = self.bytes.read(&mut buf[..most])?;
        *left -= n;
        Ok(n)
    }
}

impl Host for Fake {
    fn pick(&self, request: Request, answer: Answer) {
        let mut state = self.state();
        state.asked.push(request);
        let _ = match state.script.pop_front().expect("a picker the test expects") {
            Does::Picks(paths) => answer.send(Ok(paths.iter().map(|p| item(p)).collect())),
            Does::Cancels => answer.send(Ok(Vec::new())),
            Does::Fails => answer.send(Err(FileError::Other("no picker".into()))),
            Does::Vanishes => return,
        };
    }

    /// As Android's.
    fn filters_exactly(&self) -> bool {
        false
    }

    fn describe(&self, item: &Item) -> Result<Info, FileError> {
        let state = self.storage();
        let entry = state.storage.get(&item.location);
        entry
            .map(|e| info(&item.location, e))
            .ok_or_else(|| missing(&item.location))
    }

    fn open(&self, item: &Item) -> Result<Box<dyn Read + Send>, FileError> {
        let state = self.storage();
        let entry = state.storage.get(&item.location);
        let bytes = entry.and_then(|e| e.bytes.clone());
        Ok(Box::new(Breaking {
            bytes: io::Cursor::new(bytes.ok_or_else(|| missing(&item.location))?),
            left: state.breaks_after,
        }))
    }

    fn write(&self, item: &Item, bytes: &[u8]) -> Result<(), FileError> {
        let mut state = self.storage();
        let entry = state.storage.entry(item.location.clone());
        entry
            .or_insert(Entry {
                bytes: None,
                mime_type: None,
            })
            .bytes = Some(bytes.to_vec());
        Ok(())
    }

    fn list(&self, folder: &Item) -> Result<Vec<(Item, Info)>, FileError> {
        let state = self.storage();
        if !state.storage.contains_key(&folder.location) {
            return Err(missing(&folder.location));
        }
        let inside = |path: &str| {
            path.strip_prefix(&folder.location)
                .and_then(|p| p.strip_prefix('/'))
                .is_some_and(|p| !p.contains('/'))
        };
        let entries = state.storage.iter().filter(|(path, _)| inside(path));
        Ok(entries.map(|(p, e)| (item(p), info(p, e))).collect())
    }

    fn create(&self, folder: &Item, name: &str) -> Result<(Item, Info), FileError> {
        let mut state = self.storage();
        let path = format!("{}/{name}", folder.location);
        if state.storage.contains_key(&path) {
            return Err(FileError::Exists(name.to_string()));
        }
        let entry = Entry {
            bytes: Some(Vec::new()),
            mime_type: None,
        };
        let created = (item(&path), info(&path, &entry));
        state.storage.insert(path, entry);
        Ok(created)
    }

    fn delete(&self, item: &Item) -> Result<(), FileError> {
        let removed = self.storage().storage.remove(&item.location);
        removed.map(drop).ok_or_else(|| missing(&item.location))
    }

    fn keep(&self, folder: &Item) -> Result<String, FileError> {
        self.storage().kept.push(folder.location.clone());
        Ok(folder.location.clone())
    }

    fn reopen(&self, kept: &str) -> Result<Option<Item>, FileError> {
        let state = self.storage();
        let known = state.kept.iter().any(|k| k == kept);
        Ok((known && state.storage.contains_key(kept)).then(|| item(kept)))
    }
}

fn run<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(future)
}

fn picked(fake: &Fake, filter: FileFilter) -> PickedFile {
    run(fake.files().pick_file(filter)).expect("a picked file")
}

fn picked_folder(fake: &Fake) -> PickedFolder {
    run(fake.files().pick_folder()).expect("a picked folder")
}

fn names(entries: &[FolderEntry]) -> Vec<&str> {
    entries.iter().map(FolderEntry::name).collect()
}

#[test]
fn a_picked_file_has_its_details_and_its_contents() {
    let fake = Fake::with(&[("/Photos/cat.png", "meow", "image/png")])
        .user(Does::Picks(&["/Photos/cat.png"]));
    let file = picked(&fake, FileFilter::images());
    assert_eq!(file.name(), "cat.png");
    assert_eq!(file.size(), Some(4));
    assert_eq!(file.mime_type(), Some("image/png"));
    assert_eq!(file.check(), Ok(()));
    assert_eq!(run(file.read()).unwrap(), b"meow");
    let asked = &fake.state().asked;
    assert_eq!(
        *asked,
        [Request::Open {
            filter: FileFilter::images(),
            multiple: false
        }]
    );
}

#[test]
fn several_files_come_in_the_order_the_user_picked() {
    let fake = Fake::with(&[("/a.txt", "a", "text/plain"), ("/b.txt", "b", "text/plain")])
        .user(Does::Picks(&["/b.txt", "/a.txt"]));
    let files = run(fake.files().pick_files(FileFilter::text()));
    let names: Vec<_> = files.iter().map(PickedFile::name).collect();
    assert_eq!(names, ["b.txt", "a.txt"]);
    assert!(matches!(
        fake.state().asked[0],
        Request::Open { multiple: true, .. }
    ));
}

#[test]
fn closing_a_picker_gives_nothing() {
    let fake = Fake::default()
        .user(Does::Cancels)
        .user(Does::Cancels)
        .user(Does::Cancels)
        .user(Does::Cancels);
    let files = fake.files();
    assert_eq!(run(files.pick_file(FileFilter::new())), None);
    assert_eq!(run(files.pick_files(FileFilter::new())), []);
    assert_eq!(run(files.pick_folder()), None);
    assert_eq!(run(files.save_file("a.txt", FileFilter::text())), None);
}

#[test]
fn a_picker_that_fails_or_vanishes_counts_as_closed() {
    let fake = Fake::default().user(Does::Fails).user(Does::Vanishes);
    assert_eq!(run(fake.files().pick_file(FileFilter::new())), None);
    assert_eq!(run(fake.files().pick_folder()), None);
}

#[test]
fn a_file_the_filter_refuses_gives_an_error_when_used() {
    let fake = Fake::with(&[("/app.log", "x", "text/plain"), ("/a.md", "#", "")])
        .user(Does::Picks(&["/app.log", "/a.md"]));
    let filter = FileFilter::new().extensions(["md"]);
    let files = run(fake.files().pick_files(filter));
    let refused = FileError::WrongType {
        name: "app.log".into(),
        wanted: ".md".into(),
    };
    assert_eq!(files[0].check(), Err(refused.clone()));
    assert_eq!(run(files[0].read()), Err(refused.clone()));
    assert_eq!(run(files[0].write("y")), Err(refused.clone()));
    assert_eq!(run(files[0].open()).unwrap_err(), refused);
    assert_eq!(
        refused.to_string(),
        "app.log is not of the type asked for (.md)"
    );
    // The other one is not affected.
    assert_eq!(run(files[1].read()).unwrap(), b"#");
}

#[test]
fn a_file_that_is_gone_says_so() {
    let fake = Fake::with(&[("/a.txt", "a", "text/plain")])
        .user(Does::Picks(&["/a.txt"]))
        .user(Does::Picks(&["/never.txt"]));
    let file = picked(&fake, FileFilter::new());
    fake.state().storage.clear();
    assert_eq!(run(file.read()), Err(missing("/a.txt")));
    // Gone before it could be described: still not mistaken for a cancel.
    let file = picked(&fake, FileFilter::new());
    assert_eq!(file.check(), Err(missing("/never.txt")));
}

#[test]
fn a_reader_gives_the_file_in_pieces_and_then_ends() {
    let long = "0123456789".repeat(20_000);
    let fake = Fake::with(&[("/long.txt", &long, "text/plain")]).user(Does::Picks(&["/long.txt"]));
    let file = picked(&fake, FileFilter::text());
    run(async {
        let mut reader = file.open().await.unwrap();
        let mut all = Vec::new();
        let mut pieces = 0;
        while let Some(piece) = reader.next().await.unwrap() {
            assert!(piece.len() <= 64 * 1024);
            all.extend(piece);
            pieces += 1;
        }
        assert_eq!((all, pieces), (long.into_bytes(), 4));
        assert_eq!(reader.next().await, Ok(None));
    });
}

#[test]
fn a_read_that_breaks_is_an_error_and_not_a_short_file() {
    let fake = Fake::with(&[("/a.txt", "0123456789", "text/plain")]).user(Does::Picks(&["/a.txt"]));
    fake.state().breaks_after = Some(4);
    let file = picked(&fake, FileFilter::new());
    let broken = FileError::Other("the network went away".into());
    assert_eq!(run(file.read()), Err(broken.clone()));
    run(async {
        let mut reader = file.open().await.unwrap();
        assert_eq!(reader.next().await, Err(broken));
        assert!(reader.next().await.is_err(), "it does not start over");
    });
}

#[test]
fn a_saved_file_takes_what_is_written_to_it() {
    let fake = Fake::with(&[("/Docs/report.pdf", "", "application/pdf")])
        .user(Does::Picks(&["/Docs/report.pdf"]));
    let file = run(fake.files().save_file("report.pdf", FileFilter::pdf())).unwrap();
    run(file.write("%PDF")).unwrap();
    assert_eq!(run(file.read()).unwrap(), b"%PDF");
    assert_eq!(
        fake.state().asked[0],
        Request::Save {
            name: "report.pdf".into(),
            filter: FileFilter::pdf()
        }
    );
}

#[test]
fn a_suggested_name_is_one_name_with_an_extension() {
    let suggested = |name: &str, filter: &FileFilter| crate::suggested_name(name, filter);
    let csv = FileFilter::new().extensions(["csv", "txt"]);
    assert_eq!(suggested("sales", &csv), "sales.csv");
    assert_eq!(suggested("sales.txt", &csv), "sales.txt");
    assert_eq!(
        suggested("../../etc/passwd", &FileFilter::new()),
        "-..-etc-passwd"
    );
    assert_eq!(suggested(" 12/22: totals ", &csv), "12-22- totals.csv");
    assert_eq!(suggested("..", &FileFilter::new()), "file");
}

fn trip() -> Fake {
    Fake::with(&[
        ("/Trip/b.md", "b", "text/markdown"),
        ("/Trip/A.md", "a", "text/markdown"),
        ("/Trip/map.png", "m", "image/png"),
        ("/Trip/old/notes.md", "n", "text/markdown"),
    ])
    .folder("/Trip")
    .folder("/Trip/old")
    .user(Does::Picks(&["/Trip"]))
}

#[test]
fn a_folder_lists_its_folders_then_its_files_by_name() {
    let fake = trip();
    let folder = picked_folder(&fake);
    assert_eq!(folder.name(), "Trip");
    let all = run(folder.list(FileFilter::new())).unwrap();
    assert_eq!(names(&all), ["old", "A.md", "b.md", "map.png"]);
    let notes = run(folder.list(FileFilter::new().extensions(["md"]))).unwrap();
    assert_eq!(names(&notes), ["old", "A.md", "b.md"]);
    let FolderEntry::Folder(old) = &all[0] else {
        panic!("old is a folder")
    };
    assert_eq!(
        names(&run(old.list(FileFilter::new())).unwrap()),
        ["notes.md"]
    );
}

#[test]
fn a_folder_reads_creates_and_deletes_files() {
    let fake = trip();
    let folder = picked_folder(&fake);
    run(async {
        assert_eq!(folder.read("A.md").await.unwrap(), b"a");
        assert_eq!(folder.file("none.md").await, Ok(None));
        assert_eq!(folder.file("old").await, Ok(None), "a folder is no file");
        assert!(matches!(
            folder.read("none.md").await,
            Err(FileError::NotFound(_))
        ));

        let new = folder.create("new.txt").await.unwrap();
        new.write("hello").await.unwrap();
        assert_eq!(folder.read("new.txt").await.unwrap(), b"hello");
        assert_eq!(
            folder.create("new.txt").await,
            Err(FileError::Exists("new.txt".into()))
        );

        folder.delete(&new).await.unwrap();
        assert_eq!(folder.file("new.txt").await, Ok(None));
    });
}

#[test]
fn a_name_that_is_a_path_is_refused() {
    let fake = trip();
    let folder = picked_folder(&fake);
    for name in ["", ".", "..", "../up.txt", "a/b.txt", "a\nb"] {
        let refused = Err(FileError::InvalidName(name.into()));
        assert_eq!(run(folder.create(name)), refused);
    }
}

#[test]
fn a_folder_deletes_only_files_of_its_own() {
    let fake = trip().user(Does::Picks(&["/Trip/A.md"]));
    let folder = picked_folder(&fake);
    let elsewhere = picked(&fake, FileFilter::new());
    assert!(matches!(
        run(folder.delete(&elsewhere)),
        Err(FileError::NotFound(_))
    ));
    assert_eq!(run(folder.read("A.md")).unwrap(), b"a");
}

#[test]
fn a_kept_folder_reopens_until_it_is_gone() {
    let fake = trip();
    let kept = run(picked_folder(&fake).keep()).unwrap();
    // As after a restart: nothing but the string.
    let files = fake.files();
    let folder = run(files.reopen(&kept)).expect("the kept folder");
    assert_eq!(folder.name(), "Trip");
    assert_eq!(run(folder.read("b.md")).unwrap(), b"b");
    assert_eq!(run(files.reopen("/Other")), None);
    fake.state().storage.clear();
    assert_eq!(run(files.reopen(&kept)), None);
}

#[test]
fn the_storage_is_never_touched_on_the_calling_thread() {
    let fake = trip();
    let folder = picked_folder(&fake);
    run(async {
        folder.list(FileFilter::new()).await.unwrap();
        let file = folder.create("t.txt").await.unwrap();
        file.write("t").await.unwrap();
        file.read().await.unwrap();
        folder.keep().await.unwrap();
        folder.delete(&file).await.unwrap();
    });
    let state = fake.state();
    assert!(state.threads.len() >= 7);
    assert!(!state.threads.contains(&std::thread::current().id()));
}

#[test]
fn files_uses_the_provided_pickers_or_the_systems() {
    use morpho_core::app::App;
    use morpho_core::prelude::*;
    use morpho_core::text::FixedWidthText;
    use std::rc::Rc;

    #[component]
    fn attach(picked: State<Option<PickedFile>>) -> impl View {
        let files = crate::files();
        text("Attach").task(async move {
            picked.set(files.pick_file(FileFilter::new()).await);
        })
    }

    // Without a provider: the desktop preview's, which is always cancelled.
    assert_eq!(run(Files::new().pick_file(FileFilter::new())), None);

    let fake = Fake::with(&[("/a.txt", "a", "text/plain")]).user(Does::Picks(&["/a.txt"]));
    let files = fake.files();
    let root = component(move || {
        let picked = state(None);
        let name = picked.get().map(|f: PickedFile| f.name().to_string());
        vstack((attach(picked), text(name.unwrap_or_default()))).provide(files.clone())
    });
    let mut app = App::new(root, Rc::new(FixedWidthText));
    app.resize(Size::new(400.0, 800.0));
    let shown = |app: &mut App| format!("{:?}", app.frame());
    let start = std::time::Instant::now();
    while !shown(&mut app).contains("a.txt") {
        assert!(start.elapsed().as_secs() < 5, "the picked file never shows");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

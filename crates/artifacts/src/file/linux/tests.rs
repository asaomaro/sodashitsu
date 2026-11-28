use super::*;
use std::{
    os::unix::fs::symlink,
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-artifact-core-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> Stamp {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, bytes).unwrap();
        stamp(&fs::metadata(path).unwrap()).unwrap()
    }
    fn open(&self, name: &str, expected: Stamp) -> Result<SelectedFile> {
        SelectedFile::open(
            &self.0,
            &RelativePath::parse(name).unwrap(),
            expected,
            &cancel(),
        )
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn cancel() -> Cancellation {
    Cancellation::new(Duration::from_secs(10)).unwrap()
}

#[test]
fn streams_bounded_chunks_at_independent_offsets_without_shared_seek() {
    let f = Fixture::new();
    let bytes: Vec<_> = (0..limits::CHUNK_BYTES * 3 + 7)
        .map(|i| (i % 251) as u8)
        .collect();
    let expected = f.write("作品/out.html", &bytes);
    let selected = f.open("作品/out.html", expected).unwrap();
    assert_eq!(selected.stamp(), expected);
    let mut whole = Vec::new();
    while whole.len() < bytes.len() {
        let chunk = selected.read(whole.len() as u64, &cancel()).unwrap();
        assert!(chunk.len() <= limits::CHUNK_BYTES);
        whole.extend(chunk);
    }
    assert_eq!(whole, bytes);
    let selected = Arc::new(selected);
    let reads: Vec<_> = [12u64, 0, 70000, 4]
        .into_iter()
        .map(|offset| {
            let selected = selected.clone();
            std::thread::spawn(move || (offset, selected.read(offset, &cancel()).unwrap()))
        })
        .collect();
    for thread in reads {
        let (offset, chunk) = thread.join().unwrap();
        assert_eq!(
            chunk,
            &bytes[offset as usize..offset as usize + chunk.len()]
        );
    }
    assert!(
        selected
            .read(bytes.len() as u64, &cancel())
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        selected.read(bytes.len() as u64 + 1, &cancel()),
        Err(Error::Invalid)
    );
}
#[test]
fn empty_files_are_regular_and_do_not_underflow_the_last_byte() {
    let f = Fixture::new();
    let expected = f.write("empty", []);
    let selected = f.open("empty", expected).unwrap();
    assert_eq!(selected.read(0, &cancel()).unwrap(), Vec::<u8>::new());
    assert_eq!(selected.read(1, &cancel()), Err(Error::Invalid));
}
#[test]
fn rejects_external_and_internal_symlinks_in_every_relative_component() {
    let f = Fixture::new();
    let outside = Fixture::new();
    let expected = outside.write("private", "secret");
    symlink(&outside.0, f.0.join("directory")).unwrap();
    assert!(f.open("directory/private", expected).is_err());
    symlink(outside.0.join("private"), f.0.join("file")).unwrap();
    assert!(f.open("file", expected).is_err());
    let expected = f.write("inside/normal", "safe");
    symlink(f.0.join("inside"), f.0.join("internal")).unwrap();
    assert!(f.open("internal/normal", expected).is_err());
}
#[test]
fn rejects_stale_stamps_and_same_size_content_changes() {
    let f = Fixture::new();
    let old = f.write("file", "first");
    f.write("file", "longer");
    assert_eq!(f.open("file", old).unwrap_err(), Error::Changed);
    let current = stamp(&fs::metadata(f.0.join("file")).unwrap()).unwrap();
    let selected = f.open("file", current).unwrap();
    f.write("file", "CHANGED");
    assert_eq!(selected.read(0, &cancel()), Err(Error::Changed));
}
#[test]
fn ctime_detects_write_even_if_size_and_mtime_are_restored() {
    let f = Fixture::new();
    let expected = f.write("file", "first");
    let selected = f.open("file", expected).unwrap();
    // Set the old mtime after an equal-length overwrite. The selected ctime must differ.
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        f.write("file", "other");
        let m = fs::metadata(f.0.join("file")).unwrap();
        if (m.ctime(), m.ctime_nsec()) != selected.ctime {
            break;
        }
        assert!(
            Instant::now() < until,
            "fixture must observe a changed ctime before testing its protection"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let times = std::fs::FileTimes::new().set_modified(
        std::time::UNIX_EPOCH
            + Duration::new(
                expected.modified_seconds() as u64,
                expected.modified_nanos(),
            ),
    );
    fs::OpenOptions::new()
        .write(true)
        .open(f.0.join("file"))
        .unwrap()
        .set_times(times)
        .unwrap();
    assert_eq!(
        stamp(&fs::metadata(f.0.join("file")).unwrap()).unwrap(),
        expected
    );
    assert_eq!(selected.stat(&cancel()), Err(Error::Changed));
}
#[test]
fn refuses_fifo_swapped_immediately_before_open_without_waiting_for_a_writer() {
    let f = Fixture::new();
    let expected = f.write("file", "safe");
    let path = f.0.join("file");
    let start = Instant::now();
    let mut writer = None;
    let result = SelectedFile::open_with(
        &f.0,
        &RelativePath::parse("file").unwrap(),
        expected,
        &cancel(),
        || {
            fs::remove_file(&path).unwrap();
            assert!(
                Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
            let path = path.clone();
            writer = Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                // A regressed blocking reader is released so the test fails by
                // assertion instead of hanging the complete suite.
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(OFlag::O_NONBLOCK.bits())
                    .open(path);
            }));
        },
    );
    let elapsed = start.elapsed();
    writer.unwrap().join().unwrap();
    assert_eq!(result.unwrap_err(), Error::Invalid);
    assert!(elapsed < Duration::from_millis(500));
}
#[test]
fn rejects_file_or_parent_replacement_after_selection() {
    let f = Fixture::new();
    let expected = f.write("dir/file", "safe");
    let selected = f.open("dir/file", expected).unwrap();
    fs::rename(f.0.join("dir/file"), f.0.join("dir/old")).unwrap();
    f.write("dir/file", "safe");
    assert_eq!(selected.stat(&cancel()), Err(Error::Changed));
    let expected = f.write("second/file", "safe");
    let selected = f.open("second/file", expected).unwrap();
    fs::rename(f.0.join("second"), f.0.join("old-second")).unwrap();
    f.write("second/file", "safe");
    assert_eq!(selected.read(0, &cancel()), Err(Error::Changed));
}
#[test]
fn rejects_project_root_replacement_after_selection() {
    let f = Fixture::new();
    let root = f.0.join("root");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file"), "safe").unwrap();
    let expected = stamp(&fs::metadata(root.join("file")).unwrap()).unwrap();
    let selected = SelectedFile::open(
        &root,
        &RelativePath::parse("file").unwrap(),
        expected,
        &cancel(),
    )
    .unwrap();
    fs::rename(&root, f.0.join("old-root")).unwrap();
    fs::create_dir(&root).unwrap();
    fs::write(root.join("file"), "safe").unwrap();
    assert_eq!(selected.read(0, &cancel()), Err(Error::Changed));
}
#[test]
fn rejects_parent_moved_outside_project_during_open() {
    let f = Fixture::new();
    let outside = Fixture::new();
    let expected = f.write("dir/file", "safe");
    let result = SelectedFile::open_with(
        &f.0,
        &RelativePath::parse("dir/file").unwrap(),
        expected,
        &cancel(),
        || {
            fs::rename(f.0.join("dir"), outside.0.join("moved")).unwrap();
        },
    );
    assert!(result.is_err());
}
#[test]
fn rejects_selected_directory_and_an_oversized_sparse_file() {
    let f = Fixture::new();
    fs::create_dir(f.0.join("directory")).unwrap();
    let expected = Stamp::new(0, 0, 0, 0, 0).unwrap();
    assert_eq!(f.open("directory", expected).unwrap_err(), Error::Invalid);
    let file = File::create(f.0.join("large")).unwrap();
    file.set_len(limits::FILE_BYTES + 1).unwrap();
    assert_eq!(f.open("large", expected).unwrap_err(), Error::Limit);
}
#[test]
fn exact_maximum_size_can_be_selected_without_reading_the_whole_file() {
    let f = Fixture::new();
    let file = File::create(f.0.join("sparse")).unwrap();
    file.set_len(limits::FILE_BYTES).unwrap();
    let expected = stamp(&file.metadata().unwrap()).unwrap();
    let selected = f.open("sparse", expected).unwrap();
    assert_eq!(
        selected.read(limits::FILE_BYTES - 1, &cancel()).unwrap(),
        [0]
    );
}
#[test]
fn cancellation_and_deadline_are_checked_before_and_after_selection() {
    let f = Fixture::new();
    let expected = f.write("file", "safe");
    let stopped = cancel();
    stopped.cancel();
    assert_eq!(
        SelectedFile::open(
            &f.0,
            &RelativePath::parse("file").unwrap(),
            expected,
            &stopped
        )
        .unwrap_err(),
        Error::Cancelled
    );
    let stopped = cancel();
    let result = SelectedFile::open_with(
        &f.0,
        &RelativePath::parse("file").unwrap(),
        expected,
        &stopped,
        || stopped.cancel(),
    );
    assert_eq!(result.unwrap_err(), Error::Cancelled);
    let selected = f.open("file", expected).unwrap();
    assert_eq!(selected.read(0, &stopped), Err(Error::Cancelled));
    let expired = Cancellation::new(Duration::from_nanos(1)).unwrap();
    std::thread::sleep(Duration::from_millis(1));
    assert_eq!(selected.stat(&expired), Err(Error::Cancelled));
    assert_eq!(
        Cancellation::new(Duration::ZERO).unwrap_err(),
        Error::Invalid
    );
}
#[test]
fn selected_debug_and_failures_redact_private_paths() {
    let f = Fixture::new();
    let expected = f.write("private-sensitive-file", "secret");
    let selected = f.open("private-sensitive-file", expected).unwrap();
    assert!(!format!("{selected:?}").contains("private-sensitive-file"));
    assert_eq!(
        f.open("not-existing-secret", expected)
            .unwrap_err()
            .to_string(),
        "artifact IO failed"
    );
}
#[test]
fn deep_paths_retain_only_root_and_file_descriptors() {
    let f = Fixture::new();
    let name = vec!["d"; limits::PATH_COMPONENTS - 1].join("/") + "/file";
    let expected = f.write(&name, "safe");
    let selected = f.open(&name, expected).unwrap();
    assert_eq!(selected.directories.len(), limits::PATH_COMPONENTS - 1);
    // The chain stores identities, not File fields; repeated reads reopen only one
    // parent at a time and leave the held root and selected file usable.
    for _ in 0..3 {
        assert_eq!(selected.read(0, &cancel()).unwrap(), b"safe");
    }
}

#[test]
fn absolute_selection_follows_logical_name_but_never_switches_after_selection() {
    let f = Fixture::new();
    let expected = f.write("target/a:b\\c", b"original");
    let target = f.0.join("target/a:b\\c");
    let logical = f.0.join("alias");
    symlink(&target, &logical).unwrap();
    let m = fs::metadata(&target).unwrap();
    let selected = SelectedFile::open_absolute(
        &logical,
        &target,
        expected,
        (m.ctime(), m.ctime_nsec()),
        &cancel(),
    )
    .unwrap();
    assert_eq!(selected.read(0, &cancel()).unwrap(), b"original");
    fs::remove_file(&logical).unwrap();
    f.write("other", b"different");
    symlink(f.0.join("other"), &logical).unwrap();
    assert_eq!(selected.read(0, &cancel()), Err(Error::Changed));
}

#[test]
fn absolute_selection_rejects_fifo_without_opening_it_for_read() {
    let f = Fixture::new();
    let path = f.0.join("pipe");
    nix::unistd::mkfifo(&path, Mode::S_IRWXU).unwrap();
    let expected = Stamp::new(0, 0, 0, 0, 0).unwrap();
    assert!(SelectedFile::open_absolute(&path, &path, expected, (0, 0), &cancel()).is_err());
}

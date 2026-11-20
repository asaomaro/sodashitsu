use super::{
    budget::{FILE_BYTES, TEXT_BYTES},
    format::image_or_audio,
    *,
};
use crate::runtime::{Config, Server, ServerHandle};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::json;
use sodashitsu_protocol::pane_question::{ChoiceSource, Definition};
use std::{
    fs::{self, DirBuilder, File},
    os::unix::fs::{DirBuilderExt, symlink},
    path::PathBuf,
    time::Duration,
};
use tokio::sync::oneshot;

pub(super) const WAIT: Duration = Duration::from_secs(4);
pub(super) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
const WAV: &[u8] = b"RIFF....WAVE";

pub(super) struct Temp(pub(super) PathBuf);

impl Temp {
    pub(super) fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "soda-question-media-{}",
            sodashitsu_domain::new_id().unwrap()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    pub(super) async fn server(&self) -> ServerHandle {
        Server::start(Config {
            state_dir: self.0.join("state"),
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
        })
        .await
        .unwrap()
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).into_os_string().into_string().unwrap()
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn slot(server: &ServerHandle) -> Arc<SocketSlot> {
    let broker = server.shared.questions.clone();
    let pane = sodashitsu_domain::new_id().unwrap();
    assert!(broker.records().unwrap().sockets.insert(pane));
    Arc::new(SocketSlot { broker, pane })
}

#[test]
fn fixed_signatures_mime_aliases_and_extensions_agree() {
    for (extension, mime, data, canonical) in [
        ("png", "image/png", PNG, "image/png"),
        ("jpg", "image/jpeg", b"\xff\xd8\xff\xe0", "image/jpeg"),
        ("gif", "image/gif", b"GIF87a", "image/gif"),
        ("webp", "image/webp", b"RIFF....WEBP", "image/webp"),
        (
            "avif",
            "image/avif",
            b"\0\0\0\x18ftypmif1\0\0\0\0avifmif1",
            "image/avif",
        ),
        (
            "svg",
            "image/svg+xml",
            b"\xef\xbb\xbf <?xml version='1.0'?><!-- SVG --><!DOCTYPE svg><svg />",
            "image/svg+xml",
        ),
        ("wav", "audio/wave", WAV, "audio/wav"),
        ("mp3", "audio/mp3", b"\xff\xfb..", "audio/mpeg"),
        ("opus", "audio/opus", b"OggS", "audio/ogg"),
        (
            "m4a",
            "audio/x-m4a",
            b"\0\0\0\x18ftypM4A \0\0\0\0isomM4A ",
            "audio/mp4",
        ),
        ("aac", "audio/aac", b"\xff\xf1..", "audio/aac"),
        ("flac", "audio/flac", b"fLaC", "audio/flac"),
    ] {
        let detected = image_or_audio(data).unwrap();
        assert_eq!(detected.mime(), canonical);
        assert_eq!(Format::from_extension(extension), Some(detected));
        assert_eq!(Format::from_mime(mime), Some(detected));
    }
    for nonmedia in [
        b"".as_slice(),
        b"<html><svg>",
        b"GIF",
        b"\xff\xd8",
        b"\0\0\0\x18ftypheic\0\0\0\0heicmif1",
        b"\0\0\0\x18ftypM4A ",
        b"\0\0\0\x18ftypisom\0\0\0\0isommp42",
    ] {
        assert!(image_or_audio(nonmedia).is_none());
    }
}

#[tokio::test]
async fn repeated_image_between_choice_and_view_uses_one_snapshot_at_the_question_cap() {
    let directory = Temp::new();
    let server = directory.server().await;
    let worker = Workers::default();
    let mut choices = Vec::new();
    for index in 0..3 {
        let path = directory.path(&format!("image{index}.png"));
        fs::write(&path, PNG).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(FILE_BYTES as u64)
            .unwrap();
        choices.push(ChoiceSource {
            question: "q".into(),
            choice: index.to_string(),
            image: Some(Reference::File(path)),
            audio: None,
        });
    }
    let prepared = worker
        .prepare(
            AttachmentSources {
                choices,
                views: vec![sodashitsu_protocol::pane_question::ViewSource {
                    title: None,
                    raw: false,
                    body: ViewBody::File(directory.path("image0.png")),
                }],
            },
            Instant::now() + WAIT,
            slot(&server),
        )
        .await
        .unwrap();
    assert_eq!(prepared.media.len(), 3);
    assert_eq!(
        prepared.presentation.choices[0].image,
        Some(prepared.presentation.views[0].media)
    );
    assert!(server.shutdown().await.unwrap().complete);
}

#[test]
fn reserves_exactly_each_medium_question_and_server_capacity() {
    let server = ServerBudget::default();
    let mut held = Vec::new();
    for _ in 0..5 {
        let question = server.question();
        for _ in 0..3 {
            let mut media = question.reserve();
            media.grow(FILE_BYTES, FILE_BYTES).unwrap();
            held.push(media);
        }
        assert!(matches!(
            question.reserve().grow(1, FILE_BYTES),
            Err(Error::InvalidInput)
        ));
    }
    let question = server.question();
    let mut last = question.reserve();
    last.grow(FILE_BYTES, FILE_BYTES).unwrap();
    assert!(matches!(
        last.grow(FILE_BYTES + 1, FILE_BYTES),
        Err(Error::InvalidInput)
    ));
    assert!(matches!(
        question.reserve().grow(1, FILE_BYTES),
        Err(Error::Busy)
    ));
    last.shrink(FILE_BYTES - 1);
    question.reserve().grow(1, FILE_BYTES).unwrap();
    drop(held);
}

#[tokio::test]
async fn preparation_deduplicates_media_and_only_serializes_metadata() {
    let directory = Temp::new();
    let server = directory.server().await;
    let owner = slot(&server);
    let worker = Workers::default();
    let path = directory.path("preview.png");
    let image_link = directory.path("selected.png");
    let artifact = directory.path("notes.markdown");
    fs::write(&path, PNG).unwrap();
    symlink(&path, &image_link).unwrap();
    fs::write(&artifact, b"# A valid heading").unwrap();
    let wav = format!("data:audio/x-wav;base64,{}", STANDARD.encode(WAV));
    let input = json!({
        "title":"Ask",
        "questions":[{"id":"q", "label":"Pick", "type":"multi", "required":false, "options":[
            {"value":"one", "label":"Option", "image":image_link, "audio":wav},
            {"value":"two", "label":"Duplicate", "image":image_link, "audio":wav}
        ]}],
        "view":[{"file":artifact}, {"text":"", "title":"Blank"}]
    });
    let (_, sources) = Definition::parse(input.to_string().as_bytes())
        .unwrap()
        .into_parts();
    let prepared = worker
        .prepare(sources, Instant::now() + WAIT, owner)
        .await
        .unwrap();
    assert_eq!(prepared.media.len(), 4);
    assert_eq!(prepared.media[0].body, PNG);
    assert_eq!(prepared.media[1].body, WAV);
    assert_eq!(prepared.media[2].body, b"# A valid heading");
    assert!(prepared.media[3].body.is_empty());
    let public = serde_json::to_value(&prepared.presentation).unwrap();
    assert_eq!(
        public,
        json!({
            "choices":[{"question":"q","choice":"one","image":0,"audio":1},
                       {"question":"q","choice":"two","image":0,"audio":1}],
            "views":[{"title":"notes.markdown","media":2},{"title":"Blank","media":3}],
            "media":[{"mime":"image/png","bytes":PNG.len()},{"mime":"audio/wav","bytes":WAV.len()},
                     {"mime":"text/markdown; charset=utf-8","bytes":17},
                     {"mime":"text/plain; charset=utf-8","bytes":0}],
            "warnings":0
        })
    );
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test]
async fn checks_real_file_types_extension_data_and_byte_boundaries() {
    let directory = Temp::new();
    let server = directory.server().await;
    let owner = slot(&server);
    let worker = Workers::default();
    let boundary = directory.path("boundary.png");
    fs::write(&boundary, PNG).unwrap();
    let file = File::options().write(true).open(&boundary).unwrap();
    file.set_len(FILE_BYTES as u64).unwrap();
    let snapshot = worker
        .blocking(Instant::now() + WAIT, owner.clone(), {
            let path = boundary.clone();
            let budget = worker.budget.question();
            move |context| {
                local::file(
                    &path,
                    local::choice_format(&path, true)?,
                    budget,
                    context,
                    || {},
                )
            }
        })
        .await
        .unwrap();
    assert_eq!(snapshot.body.len(), FILE_BYTES);
    drop(snapshot);
    file.set_len(FILE_BYTES as u64 + 1).unwrap();
    let fifo = directory.path("fifo.png");
    nix::unistd::mkfifo(Path::new(&fifo), nix::sys::stat::Mode::S_IRUSR).unwrap();
    let disguised = directory.path("false.png");
    fs::write(&disguised, WAV).unwrap();
    let invalid_text = directory.path("bad.html");
    fs::write(&invalid_text, b"bad\0text").unwrap();
    for (path, format) in [
        (boundary, Format::Png),
        (fifo, Format::Png),
        (disguised, Format::Png),
        ("/dev/null".to_owned(), Format::Text),
        (invalid_text, Format::Html),
    ] {
        let bank = worker.budget.question();
        assert!(matches!(
            worker
                .blocking(Instant::now() + WAIT, owner.clone(), move |context| {
                    local::file(&path, format, bank, context, || {})
                })
                .await,
            Err(Error::InvalidInput)
        ));
    }
    let bank = worker.budget.question();
    for bad in [
        "data:image/png;base64,AA==",
        "data:image/png;base64,\nAA==",
        "data:image/png;base64,AAA",
        "data:text/plain;base64,YQ==",
        "data:image/png;base64,AA=A",
    ] {
        assert!(matches!(
            local::data(bad, true, &bank),
            Err(Error::InvalidInput)
        ));
    }
    assert!(matches!(
        local::data(
            &format!("data:image/png;base64,{}", STANDARD.encode(WAV)),
            true,
            &bank
        ),
        Err(Error::InvalidInput)
    ));
    let full = local::text("a".repeat(TEXT_BYTES), &bank).unwrap();
    assert_eq!(full.body.len(), TEXT_BYTES);
    assert!(matches!(
        local::text("a".repeat(TEXT_BYTES + 1), &bank),
        Err(Error::InvalidInput)
    ));
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test]
async fn keeps_real_read_and_media_reservations_after_the_waiter_is_cancelled() {
    let directory = Temp::new();
    let server = directory.server().await;
    let owner = slot(&server);
    let pane = owner.pane;
    let worker = Arc::new(Workers::default());
    let bank = worker.budget.question();
    let mut held = Vec::new();
    for _ in 0..2 {
        let mut reservation = bank.reserve();
        reservation.grow(FILE_BYTES, FILE_BYTES).unwrap();
        held.push(reservation);
    }
    let path = directory.path("reserved.png");
    fs::write(&path, PNG).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(FILE_BYTES as u64)
        .unwrap();
    let (entered, waiting) = oneshot::channel();
    let (release, stopped) = std::sync::mpsc::channel();
    let command = tokio::spawn({
        let worker = worker.clone();
        let bank = bank.clone();
        async move {
            worker
                .blocking(Instant::now() + WAIT, owner, move |context| {
                    local::file(&path, Format::Png, bank, context, || {
                        let _ = entered.send(());
                        let _ = stopped.recv_timeout(WAIT);
                    })
                })
                .await
        }
    });
    tokio::time::timeout(WAIT, waiting).await.unwrap().unwrap();
    command.abort();
    assert!(command.await.is_err());
    assert!(
        server
            .shared
            .questions
            .records()
            .unwrap()
            .sockets
            .contains(&pane)
    );
    assert!(matches!(
        bank.reserve().grow(1, FILE_BYTES),
        Err(Error::InvalidInput)
    ));
    release.send(()).unwrap();
    tokio::time::timeout(WAIT, async {
        while worker.pool.in_flight() != 0 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(
        !server
            .shared
            .questions
            .records()
            .unwrap()
            .sockets
            .contains(&pane)
    );
    bank.reserve().grow(FILE_BYTES, FILE_BYTES).unwrap();
    drop(held);
    assert!(server.shutdown().await.unwrap().complete);
}

#[tokio::test]
async fn loss_of_a_prepared_question_keeps_the_last_snapshot_and_releases_it_once() {
    let directory = Temp::new();
    let server = directory.server().await;
    let worker = Workers::default();
    let path = directory.path("large.png");
    fs::write(&path, PNG).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(FILE_BYTES as u64)
        .unwrap();
    let prepared = worker
        .prepare(
            AttachmentSources {
                choices: vec![ChoiceSource {
                    question: "q".into(),
                    choice: "a".into(),
                    image: Some(Reference::File(path)),
                    audio: None,
                }],
                views: vec![],
            },
            Instant::now() + WAIT,
            slot(&server),
        )
        .await
        .unwrap();
    let snapshot = prepared.media[0].clone();
    drop(prepared);
    let mut held = Vec::new();
    for _ in 0..15 {
        let bank = worker.budget.question();
        let mut bytes = bank.reserve();
        bytes.grow(FILE_BYTES, FILE_BYTES).unwrap();
        held.push(bytes);
    }
    let bank = worker.budget.question();
    assert!(matches!(
        bank.reserve().grow(1, FILE_BYTES),
        Err(Error::Busy)
    ));
    assert_eq!(snapshot.body.len(), FILE_BYTES);
    drop(snapshot);
    bank.reserve().grow(FILE_BYTES, FILE_BYTES).unwrap();
    drop(held);
    assert!(server.shutdown().await.unwrap().complete);
}

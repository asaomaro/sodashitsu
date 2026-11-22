use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::future::{Either, select};
use gtk::glib;
use serde_json::json;
use sodashitsu_tui::clipboard::{Image, read_x11_image};
use std::{
    cell::RefCell,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;
use wry::WebView;

const ACCEPTANCE_TIME: Duration = Duration::from_millis(500);
const DOCUMENT_TRANSFER: &str = "Symbol.for('soda-native-clipboard-transfer')";

pub(super) struct Clipboard {
    origin: String,
    active: RefCell<Option<Transfer>>,
}

struct Transfer {
    id: Uuid,
    reader: Option<Reader>,
}

struct Reader {
    stop: oneshot::Sender<()>,
    thread: thread::JoinHandle<()>,
}

impl Clipboard {
    pub(super) fn new(origin: String) -> Rc<Self> {
        Rc::new(Self {
            origin,
            active: RefCell::new(None),
        })
    }

    pub(super) fn paste(self: &Rc<Self>, view: &Rc<WebView>) {
        if self.active.borrow().is_some() {
            return;
        }
        let Ok(id) = sodashitsu_domain::new_id() else {
            return;
        };
        *self.active.borrow_mut() = Some(Transfer { id, reader: None });
        let deadline = Instant::now() + ACCEPTANCE_TIME;
        let (answer, mut accepted) = mpsc::channel(1);
        let mut script = self.top_level_start();
        script.push_str(&format!(
            "const id={}; return document.activeElement?.dispatchEvent(new CustomEvent(\
             'soda-native-clipboard-start', {{bubbles:true,cancelable:true,detail:id}})) === false && \
             document[{DOCUMENT_TRANSFER}] === id; }})()",
            json!(id),
        ));
        if view
            .evaluate_script_with_callback(&script, move |result| {
                let _ = answer.try_send(result == "true");
            })
            .is_err()
        {
            self.cancel();
            return;
        }
        let clipboard = Rc::downgrade(self);
        let webview = Rc::downgrade(view);
        glib::MainContext::default().spawn_local(async move {
            let accepted = matches!(
                select(
                    Box::pin(accepted.recv()),
                    glib::timeout_future(deadline.saturating_duration_since(Instant::now()))
                )
                .await,
                Either::Left((Some(true), _)),
            ) && Instant::now() < deadline;
            let Some(owner) = clipboard.upgrade() else {
                return;
            };
            let Some(result) = owner.begin_read(id, accepted) else {
                return;
            };
            drop(owner);
            let image = result.await.ok().flatten();
            let (Some(owner), Some(view)) = (clipboard.upgrade(), webview.upgrade()) else {
                return;
            };
            owner.deliver(id, image, &view);
        });
    }

    fn begin_read(&self, id: Uuid, accepted: bool) -> Option<oneshot::Receiver<Option<Image>>> {
        let mut state = self.active.borrow_mut();
        let transfer = state.as_mut().filter(|transfer| transfer.id == id)?;
        if !accepted {
            state.take();
            return None;
        }
        let (result, receive) = oneshot::channel();
        let (stop, mut cancelled) = oneshot::channel();
        let thread = thread::Builder::new()
            .name("soda-clipboard".into())
            .spawn(move || {
                let image = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok()
                    .and_then(|runtime| {
                        runtime
                            .block_on(read_x11_image(&mut cancelled))
                            .ok()
                            .flatten()
                    });
                let _ = result.send(image);
            });
        if let Ok(thread) = thread {
            transfer.reader = Some(Reader { stop, thread });
        }
        Some(receive)
    }

    fn deliver(&self, id: Uuid, image: Option<Image>, view: &WebView) {
        const END: &str = "}})); })()";
        let Some(transfer) = self.take(id) else {
            return;
        };
        if let Some(reader) = transfer.reader {
            let _ = reader.thread.join();
        }
        let mut script = self.top_level_start();
        script.push_str(&format!(
            "const id={}; if (document[{DOCUMENT_TRANSFER}] !== id) return false; delete document[{DOCUMENT_TRANSFER}]; \
             document.dispatchEvent(new CustomEvent('soda-native-clipboard-result',{{detail:{{id",
            json!(id),
        ));
        if let Some(image) = image {
            script.push_str(&format!(",mime:{},data:\"", json!(image.mime)));
            let encoded = base64::encoded_len(image.bytes.len(), true).expect("bounded image");
            script.reserve(encoded + 1 + END.len());
            STANDARD.encode_string(image.bytes, &mut script);
            script.push('"');
        }
        script.push_str(END);
        let _ = view.evaluate_script(&script);
    }

    fn take(&self, id: Uuid) -> Option<Transfer> {
        let mut state = self.active.borrow_mut();
        if state.as_ref().is_some_and(|active| active.id == id) {
            return state.take();
        }
        None
    }

    pub(super) fn cancel(&self) {
        if let Some(reader) = self
            .active
            .borrow_mut()
            .take()
            .and_then(|state| state.reader)
        {
            let _ = reader.stop.send(());
            let _ = reader.thread.join();
        }
    }

    fn top_level_start(&self) -> String {
        format!(
            "(() => {{ if (window.top !== window || location.origin !== {} || location.pathname !== '/') return false; ",
            json!(self.origin),
        )
    }
}

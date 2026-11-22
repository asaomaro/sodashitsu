use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_util::future::{Either, select};
use gtk::glib;
use serde_json::json;
use sodashitsu_tui::clipboard::{Image, read_wayland_image, read_x11_image};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Backend {
    X11,
    Wayland,
}

impl Backend {
    pub(super) fn for_display(display: &str, socket_fd: bool) -> Option<Self> {
        match display {
            "GdkX11Display" => Some(Self::X11),
            "GdkWaylandDisplay" if !socket_fd => Some(Self::Wayland),
            _ => None,
        }
    }

    pub(super) fn allows(self, display: &gtk::gdk::Display) -> bool {
        self == Self::X11 || display.list_seats().len() == 1
    }
}

pub(super) struct Clipboard {
    origin: String,
    backend: Backend,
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
    pub(super) fn new(origin: String, backend: Backend) -> Rc<Self> {
        Rc::new(Self {
            origin,
            backend,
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
            self.cancel(None);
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
        let backend = self.backend;
        let thread = thread::Builder::new()
            .name("soda-clipboard".into())
            .spawn(move || {
                let image = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .ok()
                    .and_then(|runtime| {
                        runtime
                            .block_on(async {
                                match backend {
                                    Backend::X11 => read_x11_image(&mut cancelled).await,
                                    Backend::Wayland => read_wayland_image(&mut cancelled).await,
                                }
                            })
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
        let Some(transfer) = self.take(id) else {
            return;
        };
        if let Some(reader) = transfer.reader {
            let _ = reader.thread.join();
        }
        self.dispatch(id, image, view);
    }

    fn dispatch(&self, id: Uuid, image: Option<Image>, view: &WebView) {
        const END: &str = "}})); })()";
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

    pub(super) fn cancel(&self, view: Option<&WebView>) {
        let Some(transfer) = self.active.borrow_mut().take() else {
            return;
        };
        if let Some(reader) = transfer.reader {
            let _ = reader.stop.send(());
            let _ = reader.thread.join();
        }
        if let Some(view) = view {
            self.dispatch(transfer.id, None, view);
        }
    }

    fn top_level_start(&self) -> String {
        format!(
            "(() => {{ if (window.top !== window || location.origin !== {} || location.pathname !== '/') return false; ",
            json!(self.origin),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_actual_display_and_refuses_to_guess_a_preconnected_wayland_socket() {
        assert_eq!(
            Backend::for_display("GdkX11Display", false),
            Some(Backend::X11)
        );
        assert_eq!(
            Backend::for_display("GdkX11Display", true),
            Some(Backend::X11)
        );
        assert_eq!(
            Backend::for_display("GdkWaylandDisplay", false),
            Some(Backend::Wayland)
        );
        assert_eq!(Backend::for_display("GdkWaylandDisplay", true), None);
        assert_eq!(Backend::for_display("GdkBroadwayDisplay", false), None);
    }
}

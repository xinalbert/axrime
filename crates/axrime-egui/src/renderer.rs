use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use axrime_config::Appearance;
use axrime_core::{Candidate, CandidatePage};

use crate::{PanelFrame, SoftwarePanel};

struct Request {
    number: usize,
    number_keys: bool,
    is_last: bool,
    selected_index: usize,
    candidates: Vec<Candidate>,
    scale: f32,
    appearance: Appearance,
}

impl Request {
    fn page(&self) -> CandidatePage<'_> {
        CandidatePage {
            number: self.number,
            number_keys: self.number_keys,
            is_last: self.is_last,
            selected_index: self.selected_index,
            candidates: &self.candidates,
        }
    }
}

#[derive(Default)]
struct Work {
    current: Option<Arc<Request>>,
    pending: Option<Arc<Request>>,
    ready: Option<PanelFrame>,
    closed: bool,
}

#[derive(Default)]
struct Queue {
    work: Mutex<Work>,
    wake: Condvar,
}

/// Software drawing off the input thread. One request can be drawing while the
/// newest page waits. The owner clears its visible hit regions on invalidation.
pub struct PanelRenderer {
    queue: Arc<Queue>,
    worker: Option<JoinHandle<()>>,
}

impl PanelRenderer {
    /// `notify` wakes the owner's event loop after a frame completes. It must
    /// return promptly and must not call back into the renderer.
    pub fn new(language: String, notify: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        Self::start(
            move || {
                let mut panel = SoftwarePanel::new(&[&language]);
                move |request: &Request| {
                    panel.draw(request.page(), request.scale, &request.appearance, false);
                    panel.take_frame()
                }
            },
            notify,
        )
    }

    fn start<D: FnMut(&Request) -> PanelFrame>(
        initialize: impl FnOnce() -> D + Send + 'static,
        notify: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let worker_queue = queue.clone();
        let worker = thread::Builder::new()
            .name("axrime-candidates".into())
            .spawn(move || {
                let mut draw = initialize();
                while let Some(request) = worker_queue.next() {
                    let frame = draw(&request);
                    let mut work = worker_queue.work.lock().unwrap();
                    if work
                        .current
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &request))
                    {
                        work.ready = Some(frame);
                        notify();
                    }
                }
            })?;
        Ok(Self {
            queue,
            worker: Some(worker),
        })
    }

    /// Returns true if the current frame was invalidated and a redraw queued.
    pub fn submit(&self, page: CandidatePage<'_>, scale: f32, appearance: &Appearance) -> bool {
        let mut work = self.queue.work.lock().unwrap();
        if work.closed
            || work.current.as_ref().is_some_and(|request| {
                request.number == page.number
                    && request.number_keys == page.number_keys
                    && request.is_last == page.is_last
                    && request.selected_index == page.selected_index
                    && request.candidates == page.candidates
                    && request.scale == scale
                    && &request.appearance == appearance
            })
        {
            return false;
        }
        let request = Arc::new(Request {
            number: page.number,
            number_keys: page.number_keys,
            is_last: page.is_last,
            selected_index: page.selected_index,
            candidates: page.candidates.to_vec(),
            scale,
            appearance: appearance.clone(),
        });
        work.current = Some(request.clone());
        work.pending = Some(request);
        work.ready = None;
        self.queue.wake.notify_one();
        true
    }

    pub fn clear(&self) {
        let mut work = self.queue.work.lock().unwrap();
        work.current = None;
        work.pending = None;
        work.ready = None;
    }

    pub fn take_frame(&self) -> Option<PanelFrame> {
        self.queue.work.lock().unwrap().ready.take()
    }

    /// Allow an active draw to finish after the window closes. The host must
    /// keep the module loaded until that thread exits.
    #[cfg(target_os = "windows")]
    pub fn stop_without_waiting(&mut self) {
        self.queue.close();
        drop(self.worker.take());
    }
}

impl Queue {
    fn next(&self) -> Option<Arc<Request>> {
        let work = self.work.lock().unwrap();
        let mut work = self
            .wake
            .wait_while(work, |work| work.pending.is_none() && !work.closed)
            .unwrap();
        work.pending.take()
    }

    fn close(&self) {
        let mut work = self.work.lock().unwrap();
        work.current = None;
        work.pending = None;
        work.ready = None;
        work.closed = true;
        self.wake.notify_one();
    }
}

impl Drop for PanelRenderer {
    fn drop(&mut self) {
        self.queue.close();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use axrime_core::{Engine, KeyEvent, KeyOutcome, TableDictionary};

    use super::*;

    #[test]
    fn only_the_current_page_can_publish_pixels_and_clicks() {
        const TIMEOUT: Duration = Duration::from_secs(5);
        let (drawing, entered) = mpsc::channel();
        let (resume, pause) = mpsc::channel();
        let (ready, completed) = mpsc::channel();
        let renderer = PanelRenderer::start(
            move || {
                let mut software = SoftwarePanel::new(&["zh-CN"]);
                move |request: &Request| {
                    drawing.send(request.number).unwrap();
                    pause.recv_timeout(TIMEOUT).unwrap();
                    software.draw(request.page(), request.scale, &request.appearance, false);
                    software.take_frame()
                }
            },
            move || ready.send(()).unwrap(),
        )
        .unwrap();

        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let first = session.view().page.unwrap().candidates.to_vec();
        let first = CandidatePage {
            candidates: &first,
            ..session.view().page.unwrap()
        };
        let appearance = Appearance::default();
        assert!(renderer.submit(first, 1.0, &appearance));
        assert_eq!(entered.recv_timeout(TIMEOUT).unwrap(), 0);
        assert!(!renderer.submit(first, 1.0, &appearance));
        let unnumbered = CandidatePage {
            number_keys: false,
            ..first
        };
        assert!(renderer.submit(unnumbered, 1.0, &appearance));
        assert!(!renderer.submit(unnumbered, 1.0, &appearance));

        session.process_key(KeyEvent::PageDown);
        let second = session.view().page.unwrap();
        assert!(renderer.submit(second, 1.0, &appearance));
        assert!(renderer.submit(first, 1.0, &appearance));
        assert!(renderer.submit(second, 1.0, &appearance));
        resume.send(()).unwrap();
        assert_eq!(entered.recv_timeout(TIMEOUT).unwrap(), 1);
        assert!(renderer.take_frame().is_none());

        renderer.clear();
        assert!(renderer.submit(second, 1.0, &appearance));
        resume.send(()).unwrap();
        assert_eq!(entered.recv_timeout(TIMEOUT).unwrap(), 1);
        assert!(renderer.take_frame().is_none());
        assert!(completed.try_recv().is_err());

        resume.send(()).unwrap();
        completed.recv_timeout(TIMEOUT).unwrap();
        let frame = renderer.take_frame().unwrap();
        let selected = frame
            .click(40.0, 20.0)
            .and_then(|action| action.key())
            .unwrap();
        assert_eq!(
            session.process_key(selected),
            KeyOutcome::Commit("丙".into())
        );
        renderer.clear();
        assert!(renderer.take_frame().is_none());
    }
}

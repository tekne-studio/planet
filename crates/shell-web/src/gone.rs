//! The engine's end: a panic, or its GPU lost. After either, nothing of the
//! engine can be asked again: what a panic held borrowed stays borrowed, and
//! a lost device draws no more. The first end is said once, to the console
//! with its cause and to the page, and what the browser still calls ends
//! quietly here.
//!
//! The word that it ended stands outside the engine's state, which a panic
//! may leave borrowed.

use std::cell::Cell;
use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;

use js_sys::Function;
use wasm_bindgen::JsValue;
use web_sys::{AudioContext, AudioContextState, WebSocket};

static GONE: AtomicBool = AtomicBool::new(false);

thread_local! {
    static TELL: Cell<Option<Function>> = const { Cell::new(None) };
    // What the browser runs on for the engine with nobody asking: held here
    // too, since the state that holds them may be past reaching.
    static LINK: Cell<Option<WebSocket>> = const { Cell::new(None) };
    static SOUND: Cell<Option<AudioContext>> = const { Cell::new(None) };
}

/// Whether the engine has ended.
pub fn is() -> bool {
    GONE.load(Ordering::Relaxed)
}

/// Ends the engine at the first panic, whose words and stack the console keeps.
pub fn at_a_panic() {
    std::panic::set_hook(Box::new(|info| {
        end(|| console_error_panic_hook::hook(info));
    }));
}

/// Ends the engine because its GPU is lost: `why` is the browser's word.
pub fn lost(why: &str) {
    end(|| log::error!("the GPU was lost: {why}"));
}

/// Who is told, once, that the engine ended: the page.
pub fn tells(page: Function) {
    TELL.set(Some(page));
}

/// The socket closed as the engine ends, in place of the one before it.
pub fn closes_link(socket: &WebSocket) {
    LINK.set(Some(socket.clone()));
}

/// The sound closed as the engine ends, in place of the one before it.
pub fn closes_sound(context: &AudioContext) {
    SOUND.set(Some(context.clone()));
}

/// `handler` while the engine lives, and nothing after: what the browser is
/// given to call.
pub fn while_alive<E>(mut handler: impl FnMut(E)) -> impl FnMut(E) {
    move |event| {
        if !is() {
            handler(event);
        }
    }
}

/// Runs `task` beside the frames, no further once the engine ended.
pub fn spawn(task: impl Future<Output = ()> + 'static) {
    let mut task = Box::pin(task);
    wasm_bindgen_futures::spawn_local(poll_fn(move |context| match is() {
        true => Poll::Ready(()),
        false => task.as_mut().poll(context),
    }));
}

fn end(say: impl FnOnce()) {
    if GONE.swap(true, Ordering::Relaxed) {
        return;
    }
    say();
    if let Some(socket) = LINK.take() {
        let _ = socket.close();
    }
    if let Some(context) = SOUND.take()
        && context.state() != AudioContextState::Closed
    {
        let _ = context.close();
    }
    if let Some(page) = TELL.take() {
        let _ = page.call0(&JsValue::NULL);
    }
}

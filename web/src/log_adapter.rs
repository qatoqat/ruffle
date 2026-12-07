use js_sys::Function;
use ruffle_core::backend::log::LogBackend;
use std::{cell::RefCell, rc::Rc};
use tracing_subscriber::Registry;
use tracing_subscriber::layer::Layered;
use tracing_wasm::WASMLayer;
use wasm_bindgen::{JsCast, JsValue};

pub struct WebLogBackend {
    trace_observer: Rc<RefCell<JsValue>>,
}

impl WebLogBackend {
    pub fn new(trace_observer: Rc<RefCell<JsValue>>) -> Self {
        Self { trace_observer }
    }
}

impl LogBackend for WebLogBackend {
    fn avm_trace(&self, message: &str) {
        tracing::info!(target: "avm_trace", "{}", message);
        if let Some(function) = self.trace_observer.borrow().dyn_ref::<Function>() {
            let _ = function.call1(function, &JsValue::from_str(message));
        }
    }

    fn avm_warning(&self, message: &str) {
        tracing::info!(target: "avm_warning", "{}", message);
    }
}

/// What an instance's log lines go to: the browser's console.
#[cfg(not(feature = "glacier"))]
pub type LogSubscriber = Layered<WASMLayer, Registry>;
/// And the page's own log (`glacier::Page::log`).
#[cfg(feature = "glacier")]
pub type LogSubscriber = Layered<WASMLayer, Layered<Option<crate::glacier::LogLayer>, Registry>>;

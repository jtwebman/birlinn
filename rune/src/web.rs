//! Embed Rune in an ordinary page and send events from real HTML controls.
use rune::{App, AppHandle, Tx};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Element, Event, FormData, HtmlCanvasElement, HtmlFormElement};

/// Look up a real HTML element. Fail early if the page and the app disagree.
pub fn element(id: &str) -> Result<Element, JsValue> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .ok_or_else(|| JsValue::from_str(&format!("missing page element #{id}")))
}

/// The container sets the width. Rune sizes the canvas to the view's height.
/// The host keeps its own keyboard focus and scrolling.
pub fn mount<S: 'static>(app: App<S>, id: &str) -> Result<(), JsValue> {
    if !element(id)?.is_instance_of::<HtmlCanvasElement>() {
        return Err(JsValue::from_str(&format!("#{id} must be a canvas")));
    }
    app.canvas_id(id)
        .fit_content_height()
        .preserve_host_focus(true)
        .try_run()
        .map_err(|reason| JsValue::from_str(&reason))
}

/// Keep this binding in the view's state. Dropping it removes the listener.
#[must_use = "dropping the binding disconnects the HTML control"]
pub struct Binding {
    event: &'static str,
    target: Element,
    callback: Closure<dyn FnMut(Event)>,
}

impl Binding {
    pub fn element(&self) -> &Element {
        &self.target
    }
}

impl Drop for Binding {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback(
            self.event,
            self.callback.as_ref().unchecked_ref(),
        );
    }
}

fn bind(
    target: Element,
    event: &'static str,
    callback: impl FnMut(Event) + 'static,
) -> Result<Binding, JsValue> {
    let callback = Closure::wrap(Box::new(callback) as Box<dyn FnMut(Event)>);
    target.add_event_listener_with_callback(event, callback.as_ref().unchecked_ref())?;
    Ok(Binding {
        target,
        event,
        callback,
    })
}

/// Dispatch a DOM click through the same state update used by a Rune button.
pub fn on_click<S: 'static>(
    target: Element,
    app: AppHandle<S>,
    update: fn(&mut S, &mut Tx),
) -> Result<Binding, JsValue> {
    bind(target, "click", move |_| app.update(update))
}

/// Listen to native form submissions after browser validation. A form's
/// named values stay in the browser. Only the parsed Rust value crosses into
/// the state update. Return `None` to reject a value without sending it.
pub fn on_submit<S: 'static, T: Send + 'static>(
    target: Element,
    app: AppHandle<S>,
    parse: impl Fn(&FormData) -> Option<T> + 'static,
    update: fn(&mut S, T, &mut Tx),
) -> Result<Binding, JsValue> {
    let form = target
        .clone()
        .dyn_into::<HtmlFormElement>()
        .map_err(|_| JsValue::from_str("expected a form element"))?;
    bind(target, "submit", move |event| {
        event.prevent_default();
        if let Ok(data) = FormData::new_with_form(&form)
            && let Some(value) = parse(&data)
        {
            app.update(move |state, tx| update(state, value, tx));
        }
    })
}

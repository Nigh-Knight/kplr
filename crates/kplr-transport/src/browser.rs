//! reqwest's WASM executor does not expose Fetch redirect policy. Keep its shared
//! request builder, but execute with redirect:error so credentials cannot escape.
use js_sys::{Function, Promise, Reflect, Uint8Array};
use kplr_core::{Error, Result};
use reqwest::{
    header::{HeaderMap, HeaderName, HeaderValue},
    StatusCode,
};
use wasm_bindgen::{closure::Closure, JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    AbortController, ReadableStreamDefaultReader, RequestCache, RequestCredentials, RequestInit,
    RequestMode, RequestRedirect,
};

use crate::{config::invalid, map_status, WireResponse, MAX_ERROR_BYTES, MAX_OBJECT_BYTES};

struct AbortOnDrop {
    controller: AbortController,
    timer: JsValue,
    _callback: Closure<dyn FnMut()>,
}
impl AbortOnDrop {
    fn new() -> Result<Self> {
        let controller = AbortController::new().map_err(js_error)?;
        let to_abort = controller.clone();
        let callback = Closure::<dyn FnMut()>::new(move || to_abort.abort());
        let global = js_sys::global();
        let set_timeout: Function = Reflect::get(&global, &JsValue::from_str("setTimeout"))
            .map_err(js_error)?
            .dyn_into()
            .map_err(js_error)?;
        let timer = set_timeout
            .call2(&global, callback.as_ref(), &JsValue::from_f64(60_000.0))
            .map_err(js_error)?;
        Ok(Self {
            controller,
            timer,
            _callback: callback,
        })
    }
}
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.controller.abort();
        let global = js_sys::global();
        if let Ok(value) = Reflect::get(&global, &JsValue::from_str("clearTimeout")) {
            if let Ok(clear) = value.dyn_into::<Function>() {
                let _ = clear.call1(&global, &self.timer);
            }
        }
    }
}

fn js_error<T>(_: T) -> Error {
    Error::Unavailable
}

pub(crate) async fn execute(request: reqwest::Request) -> Result<WireResponse> {
    let abort = AbortOnDrop::new()?;
    let init = RequestInit::new();
    init.set_method(request.method().as_str());
    init.set_redirect(RequestRedirect::Error);
    init.set_credentials(RequestCredentials::Omit);
    init.set_cache(RequestCache::NoStore);
    init.set_mode(RequestMode::Cors);
    init.set_referrer("");
    init.set_signal(Some(&abort.controller.signal()));
    let headers = web_sys::Headers::new().map_err(js_error)?;
    for (name, value) in request.headers() {
        headers
            .set(
                name.as_str(),
                value.to_str().map_err(|_| invalid("invalid HTTP header"))?,
            )
            .map_err(js_error)?;
    }
    init.set_headers(headers.as_ref());
    if let Some(body) = request.body() {
        let body = body
            .as_bytes()
            .ok_or_else(|| invalid("unsupported request body"))?;
        init.set_body(&Uint8Array::from(body));
    }
    let browser_request =
        web_sys::Request::new_with_str_and_init(request.url().as_str(), &init).map_err(js_error)?;
    // Global fetch supports both Window and WorkerGlobalScope.
    let global = js_sys::global();
    let fetch: Function = Reflect::get(&global, &JsValue::from_str("fetch"))
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let promise: Promise = fetch
        .call1(&global, &browser_request)
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let response: web_sys::Response = JsFuture::from(promise)
        .await
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    let status = StatusCode::from_u16(response.status())
        .map_err(|_| invalid("invalid object response status"))?;
    if response.redirected() || status.is_redirection() {
        return Err(invalid("object store redirects are forbidden"));
    }
    let limit = if status.is_success() {
        MAX_OBJECT_BYTES
    } else {
        MAX_ERROR_BYTES
    };
    let mut response_headers = HeaderMap::new();
    for name in ["etag", "content-length"] {
        if let Some(value) = response.headers().get(name).map_err(js_error)? {
            response_headers.insert(
                HeaderName::from_static(name),
                HeaderValue::from_str(&value).map_err(|_| invalid("invalid response header"))?,
            );
        }
    }
    if response_headers
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|size| size > limit as u64)
    {
        return if status.is_success() {
            Err(invalid("object exceeds transport size limit"))
        } else {
            Err(map_status(status, &[]))
        };
    }
    let mut bytes = Vec::new();
    if let Some(body) = response.body() {
        let reader: ReadableStreamDefaultReader = body.get_reader().dyn_into().map_err(js_error)?;
        loop {
            let result = match JsFuture::from(reader.read()).await {
                Ok(result) => result,
                Err(_) if !status.is_success() => return Err(map_status(status, &bytes)),
                Err(_) => return Err(Error::Unavailable),
            };
            if Reflect::get(&result, &JsValue::from_str("done"))
                .map_err(js_error)?
                .as_bool()
                == Some(true)
            {
                break;
            }
            let chunk: Uint8Array = Reflect::get(&result, &JsValue::from_str("value"))
                .map_err(js_error)?
                .dyn_into()
                .map_err(js_error)?;
            let size = chunk.length() as usize;
            if size > limit - bytes.len() {
                return if status.is_success() {
                    Err(invalid("object exceeds transport size limit"))
                } else {
                    Err(map_status(status, &bytes))
                };
            }
            let offset = bytes.len();
            bytes.resize(offset + size, 0);
            chunk.copy_to(&mut bytes[offset..]);
        }
        reader.release_lock();
    }
    Ok(WireResponse {
        status,
        headers: response_headers,
        bytes,
    })
}

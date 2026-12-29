//! Browser-side client for the Web Edition capability discovery endpoint.
//!
//! This is a real network request. A static frontend without a configured backend reports
//! the endpoint as unreachable; it never assumes backend features are available.

use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

pub async fn fetch_capabilities() -> Result<String, String> {
    let window = web_sys::window().ok_or_else(|| "Browser window is unavailable".to_string())?;
    let value = JsFuture::from(window.fetch_with_str("/api/v1/capabilities"))
        .await
        .map_err(|error| format!("Capability request failed: {error:?}"))?;
    let response = value
        .dyn_into::<web_sys::Response>()
        .map_err(|_| "Capability endpoint returned an invalid response object".to_string())?;

    if !response.ok() {
        return Err(format!("Capability endpoint returned HTTP {}", response.status()));
    }

    let body = JsFuture::from(
        response
            .json()
            .map_err(|error| format!("Could not read capability JSON: {error:?}"))?,
    )
    .await
    .map_err(|error| format!("Capability response JSON failed: {error:?}"))?;

    let serialized = js_sys::JSON::stringify(&body)
        .map_err(|error| format!("Could not serialize capability response: {error:?}"))?
        .as_string()
        .ok_or_else(|| "Capability response was not a JSON string".to_string())?;

    let parsed: serde_json::Value =
        serde_json::from_str(&serialized).map_err(|error| format!("Malformed capability JSON: {error}"))?;

    let capabilities = parsed
        .get("data")
        .and_then(|data| data.get("capabilities"))
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Response is missing data.capabilities array".to_string())?;

    if parsed.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        return Err("Capability response did not declare ok=true".to_string());
    }

    if capabilities.iter().any(|item| {
        item.get("id").and_then(serde_json::Value::as_str).is_none()
            || item.get("mode").and_then(serde_json::Value::as_str).is_none()
            || item.get("status").and_then(serde_json::Value::as_str).is_none()
    }) {
        return Err("Capability entry is missing required id, mode, or status fields".to_string());
    }

    Ok(serialized)
}

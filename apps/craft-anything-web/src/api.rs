//! Browser-side authenticated client for Web Edition capability discovery.
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

pub async fn fetch_capabilities(base_url: &str, token: &str) -> Result<String, String> {
    if token.trim().is_empty() {
        return Err("Enter the API bearer token in Settings before connecting.".to_string());
    }
    let base = base_url.trim().trim_end_matches('/');
    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err("API base URL must begin with http:// or https://".to_string());
    }
    if base.contains('@') {
        return Err("Credentials embedded in the API URL are not allowed.".to_string());
    }

    let headers = web_sys::Headers::new()
        .map_err(|error| format!("Could not create request headers: {error:?}"))?;
    headers.append("authorization", &format!("Bearer {}", token.trim()))
        .map_err(|error| format!("Could not set authorization header: {error:?}"))?;
    headers.append("accept", "application/json")
        .map_err(|error| format!("Could not set Accept header: {error:?}"))?;

    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    init.set_headers(&headers);
    let request = web_sys::Request::new_with_str_and_init(&format!("{base}/api/v1/capabilities"), &init)
        .map_err(|error| format!("Could not construct capability request: {error:?}"))?;

    let window = web_sys::window().ok_or_else(|| "Browser window is unavailable".to_string())?;
    let value = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|error| format!("Capability request failed: {error:?}"))?;
    let response = value.dyn_into::<web_sys::Response>()
        .map_err(|_| "Capability endpoint returned an invalid response object".to_string())?;
    if !response.ok() {
        return Err(match response.status() {
            401 => "HTTP 401: token is missing or invalid.".to_string(),
            403 => "HTTP 403: frontend origin is not permitted by backend CORS.".to_string(),
            status => format!("Capability endpoint returned HTTP {status}"),
        });
    }

    let body = JsFuture::from(response.json()
        .map_err(|error| format!("Could not read capability JSON: {error:?}"))?)
        .await
        .map_err(|error| format!("Capability response JSON failed: {error:?}"))?;
    let serialized = js_sys::JSON::stringify(&body)
        .map_err(|error| format!("Could not serialize capability response: {error:?}"))?
        .as_string().ok_or_else(|| "Capability response was not a JSON string".to_string())?;
    let parsed: serde_json::Value = serde_json::from_str(&serialized)
        .map_err(|error| format!("Malformed capability JSON: {error}"))?;
    let capabilities = parsed.get("data")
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

//! Authenticated API client for the Web Edition backend.
use serde::Deserialize;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::JsFuture;

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub description: String,
    pub revision: u64,
    pub created_at: String,
    pub updated_at: String,
}

async fn request_json(base_url: &str, token: &str, route: &str, method: &str, body: Option<String>) -> Result<serde_json::Value, String> {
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
    if body.is_some() {
        headers.append("content-type", "application/json")
            .map_err(|error| format!("Could not set Content-Type header: {error:?}"))?;
    }

    let init = web_sys::RequestInit::new();
    init.set_method(method);
    init.set_headers(&headers);
    if let Some(body) = body {
        init.set_body(&wasm_bindgen::JsValue::from_str(&body));
    }
    let request = web_sys::Request::new_with_str_and_init(&format!("{base}{route}"), &init)
        .map_err(|error| format!("Could not construct API request: {error:?}"))?;

    let window = web_sys::window().ok_or_else(|| "Browser window is unavailable".to_string())?;
    let value = JsFuture::from(window.fetch_with_request(&request)).await
        .map_err(|error| format!("API request failed: {error:?}"))?;
    let response = value.dyn_into::<web_sys::Response>()
        .map_err(|_| "API returned an invalid response object".to_string())?;

    let body = JsFuture::from(response.json()
        .map_err(|error| format!("Could not read API JSON: {error:?}"))?).await
        .map_err(|error| format!("API response JSON failed: {error:?}"))?;
    let serialized = js_sys::JSON::stringify(&body)
        .map_err(|error| format!("Could not serialize API response: {error:?}"))?
        .as_string().ok_or_else(|| "API response was not a JSON string".to_string())?;
    let parsed: serde_json::Value = serde_json::from_str(&serialized)
        .map_err(|error| format!("Malformed API JSON: {error}"))?;

    if !response.ok() || parsed.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        let code = parsed.pointer("/error/code").and_then(serde_json::Value::as_str).unwrap_or("HTTP_ERROR");
        let message = parsed.pointer("/error/message").and_then(serde_json::Value::as_str)
            .map(str::to_string).unwrap_or_else(|| format!("API returned HTTP {}", response.status()));
        return Err(format!("{code}: {message}"));
    }
    Ok(parsed.get("data").cloned().unwrap_or(serde_json::Value::Null))
}

pub async fn fetch_capabilities(base: &str, token: &str) -> Result<String, String> {
    let data = request_json(base, token, "/api/v1/capabilities", "GET", None).await?;
    let capabilities = data.get("capabilities").and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Response is missing capabilities array".to_string())?;
    if data.get("version").and_then(serde_json::Value::as_str).is_none()
        || capabilities.iter().any(|item| {
            item.get("id").and_then(serde_json::Value::as_str).is_none()
                || item.get("mode").and_then(serde_json::Value::as_str).is_none()
                || item.get("status").and_then(serde_json::Value::as_str).is_none()
        }) {
        return Err("Capability response has invalid required fields".to_string());
    }
    serde_json::to_string(&data).map_err(|error| format!("Could not serialize capabilities: {error}"))
}

pub async fn fetch_projects(base: &str, token: &str) -> Result<Vec<Project>, String> {
    let data = request_json(base, token, "/api/v1/projects", "GET", None).await?;
    serde_json::from_value(data.get("projects").cloned().unwrap_or(serde_json::Value::Null))
        .map_err(|error| format!("Invalid project list payload: {error}"))
}

pub async fn create_project(base: &str, token: &str, name: &str, description: &str) -> Result<Project, String> {
    let body = serde_json::json!({ "name": name, "description": description }).to_string();
    let data = request_json(base, token, "/api/v1/projects", "POST", Some(body)).await?;
    serde_json::from_value(data.get("project").cloned().unwrap_or(serde_json::Value::Null))
        .map_err(|error| format!("Invalid created project payload: {error}"))
}

pub async fn delete_project(base: &str, token: &str, id: &str) -> Result<(), String> {
    if !valid_project_id(id) {
        return Err("Project ID format is invalid.".to_string());
    }
    request_json(base, token, &format!("/api/v1/projects/{id}"), "DELETE", None).await?;
    Ok(())
}

fn valid_project_id(id: &str) -> bool {
    id.strip_prefix("prj_").is_some_and(|hex| {
        hex.len() == 24 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub async fn update_project(base: &str, token: &str, id: &str, revision: u64, name: &str, description: &str) -> Result<Project, String> {
    if !valid_project_id(id) {
        return Err("Project ID format is invalid.".to_string());
    }
    let body = serde_json::json!({ "revision": revision, "name": name, "description": description }).to_string();
    let data = request_json(base, token, &format!("/api/v1/projects/{id}"), "PATCH", Some(body)).await?;
    serde_json::from_value(data.get("project").cloned().unwrap_or(serde_json::Value::Null))
        .map_err(|error| format!("Invalid updated project payload: {error}"))
}

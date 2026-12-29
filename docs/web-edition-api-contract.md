# Craft Anything Web Edition — API Contract (Foundation)

Status: Draft contract for implementation
Branch: `web-full-edition-foundation`
Purpose: define the browser/backend boundary before wiring UI actions. This document does not claim endpoints already exist.

## Design rules

- Browser frontend is the product UI. Windows 7/8/8.1 are host OS targets through a compatible browser.
- Keep pure local analysis in WASM; backend is responsible for host/system-bound operations and AI providers.
- All endpoints use HTTPS in deployed environments. JSON requests/responses use UTF-8.
- The frontend must display operation state and actual backend response; never fake a completed action.
- Provider secrets stay server-side. Never put server keys in WASM, JavaScript bundles, IndexedDB, or browser logs.
- Each operation returns a request/job identifier. Jobs support polling and cancellation.
- Authentication and authorization are mandatory for private projects and consequential operations.
- Consent gates must be explicit before tool calls that execute code, modify files, install tools, access devices, or rebuild projects.

## Shared response envelope

Success:
```json
{
  "ok": true,
  "request_id": "req_<server-generated>",
  "data": {}
}
```

Error:
```json
{
  "ok": false,
  "request_id": "req_<server-generated>",
  "error": {
    "code": "CAPABILITY_UNAVAILABLE",
    "message": "This capability is not available in the current deployment.",
    "remediation": "Configure the backend worker for this capability."
  }
}
```

Do not expose stack traces, local filesystem paths, environment variables, or secret material in error responses.

## Capability discovery

### `GET /api/v1/capabilities`

Response data:
```json
{
  "version": "1",
  "deployment": "browser-backend",
  "capabilities": [
    {
      "id": "local.analysis.binary",
      "mode": "browser",
      "status": "available",
      "requires_consent": false
    },
    {
      "id": "engine.ghidra",
      "mode": "backend",
      "status": "unavailable",
      "requires_consent": true,
      "reason": "Worker is not configured"
    }
  ]
}
```

Allowed modes: `browser`, `backend`, `bridge`.
Allowed statuses: `available`, `unavailable`, `permission_required`, `degraded`.
The frontend uses this response to enable/disable actions and provide truthful explanations.

## Projects

- `GET /api/v1/projects` — list authorized project metadata.
- `POST /api/v1/projects` — create project; body includes `name` and optional `description`.
- `GET /api/v1/projects/{project_id}` — project metadata and revision.
- `PATCH /api/v1/projects/{project_id}` — update metadata using optimistic revision.
- `DELETE /api/v1/projects/{project_id}` — delete project after confirmation.

Project IDs are server-generated opaque IDs. The browser must not assume paths on the server.

## Targets and analysis

- Local file triage, supported static formats, JavaScript analysis, disassembly primitives: execute in the WASM worker where supported.
- `POST /api/v1/projects/{project_id}/targets` — register a target file that the user explicitly uploads or selects for server-side processing.
- `GET /api/v1/targets/{target_id}` — metadata and processing status.
- `POST /api/v1/targets/{target_id}/analysis-jobs` — enqueue backend analysis.

Uploads require a configurable size ceiling, content-type sniffing, and explicit UI notice that the selected file will leave the browser. Local WASM analysis must not upload files implicitly.

## Jobs

- `GET /api/v1/jobs/{job_id}` — job state/progress/result summary.
- `POST /api/v1/jobs/{job_id}/cancel` — request cancellation.

Job state enum: `queued`, `running`, `succeeded`, `failed`, `cancel_requested`, `cancelled`.
Progress fields: `stage`, `completed`, `total` (nullable), `message`.
The backend must enforce execution timeouts, output limits, and worker isolation.

## AI and agent operations

- `POST /api/v1/agent/conversations` — create a conversation bound to a project and allowed capability set.
- `POST /api/v1/agent/conversations/{conversation_id}/messages` — submit a message.
- `GET /api/v1/agent/conversations/{conversation_id}/events` — stream events using Server-Sent Events where supported; polling fallback is required for legacy browsers.
- `POST /api/v1/agent/tool-calls/{call_id}/approve` — grant explicit per-call consent.
- `POST /api/v1/agent/tool-calls/{call_id}/deny` — deny the proposed call.

Tool execution events must disclose tool ID, concise purpose, requested effects and consent status before execution. Agent access is scoped to the project and capability set.

## External engines and device tools

Backend workers may expose Ghidra, ADB, Frida, JADX or other tools only when installed and detected by the backend. They must be represented by capability discovery. Never claim that browser APIs alone can execute host programs or access arbitrary devices.

## Browser persistence

- IndexedDB/OPFS is the default for local project cache and locally analyzed artifacts.
- Browser storage is treated as best-effort; user-facing export/import is required.
- Store no API provider secrets in browser persistence.
- Local browser files remain local unless the user invokes a clearly labeled upload action.

## Versioning and compatibility

- Prefix APIs with `/api/v1`.
- Include server API version in capability response.
- Add schema compatibility tests before introducing breaking changes.
- Legacy browser support must use feature detection and polling fallbacks where SSE, WebSocket, OPFS, or other APIs are not present.
- Do not equate a Windows OS version with browser API support; test concrete browser builds.

## Implementation checklist

- [ ] API types and validation schemas added to source.
- [ ] Capability endpoint implemented with truthful live status.
- [ ] Authentication, project authorization, consent and audit records implemented.
- [ ] Job lifecycle and cancellation implemented.
- [ ] Frontend API client handles network, auth, timeout, malformed response and unsupported deployment.
- [ ] Browser tests cover capability state and failure paths.
- [ ] No feature is marked available before a real handler and test exist.

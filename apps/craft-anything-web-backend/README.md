# Craft Anything Web Edition Backend

This directory contains a small Node.js backend for the browser edition. It currently implements authenticated project CRUD and capability discovery. It does **not** provide builds, external engines, agent tools, or AI providers.

## Requirements

- Node.js 18 or newer (built-in HTTP, crypto, and filesystem modules only).
- Run on a trusted machine. Production deployments should use HTTPS behind a reverse proxy.
- Never expose the backend publicly with its loopback development settings.

## Run locally

From this directory:

```sh
# Linux/macOS shell
export CRAFT_ANYTHING_API_TOKEN="$(node -e 'console.log(require("crypto").randomBytes(32).toString("hex"))')"
export HOST=127.0.0.1
export PORT=8787
export CRAFT_ANYTHING_ALLOWED_ORIGIN=http://127.0.0.1:8771
node server.js
```

PowerShell:

```powershell
$env:CRAFT_ANYTHING_API_TOKEN = (node -e "console.log(require('crypto').randomBytes(32).toString('hex'))")
$env:HOST = "127.0.0.1"
$env:PORT = "8787"
$env:CRAFT_ANYTHING_ALLOWED_ORIGIN = "http://127.0.0.1:8771"
node server.js
```

The server stores project metadata under `./data/projects.json` by default. Set `CRAFT_ANYTHING_DATA_DIR` to choose a different data directory. The file is created with restrictive permissions and is never served by the HTTP routes.

## Routes

All API routes require `Authorization: Bearer <token>`.

- `GET /api/v1/capabilities`
- `GET /api/v1/projects`
- `POST /api/v1/projects` — JSON `{ "name": "Project", "description": "optional" }`
- `GET /api/v1/projects/{prj_<24 hex chars>}`
- `PATCH /api/v1/projects/{id}` — includes current `revision` to prevent lost updates
- `DELETE /api/v1/projects/{id}`

Success and error envelopes follow `docs/web-edition-api-contract.md`. The service limits request bodies to 64 KiB, validates project IDs and fields, uses constant-time bearer token comparison, and persists changes atomically through a temporary file and rename. Project mutations are serialized: revision checks happen inside the transaction, and in-memory state is replaced only after the durable write succeeds.

## Browser setup

Serve the Trunk frontend at `http://127.0.0.1:8771` and configure `CRAFT_ANYTHING_ALLOWED_ORIGIN` to that exact origin. In the Web Edition settings, enter the API base URL and token. Browser-to-backend requests require CORS to match the frontend origin exactly.

For remote deployments, use HTTPS and a proper identity provider/session system; this bearer-token scheme is intended as a local development foundation, not multi-user production authentication.

## Tests

No server or third-party packages are required for the test suite. From this directory, run:

```sh
npm test
```

The test harness starts an isolated backend with a temporary data directory and random token, then checks authentication, exact-origin CORS, payload limits, capability discovery, project CRUD, invalid IDs, and revision conflicts. It stops the server and removes its temporary data after the run.

// Craft Anything Web Edition API — minimal Node.js LTS backend.
// Project data persists in a private JSON store. Never serve the store as static content.
"use strict";

const http = require("node:http");
const fs = require("node:fs/promises");
const path = require("node:path");
const crypto = require("node:crypto");

const HOST = process.env.HOST || "127.0.0.1";
const PORT = Number.parseInt(process.env.PORT || "8787", 10);
const DATA_DIR = path.resolve(process.env.CRAFT_ANYTHING_DATA_DIR || "./data");
const STORE_PATH = path.join(DATA_DIR, "projects.json");
const API_TOKEN = process.env.CRAFT_ANYTHING_API_TOKEN || "";
const ALLOWED_ORIGIN = process.env.CRAFT_ANYTHING_ALLOWED_ORIGIN || "http://127.0.0.1:8771";
const MAX_BODY_BYTES = 64 * 1024;
const ID_RE = /^prj_[a-f0-9]{24}$/;

if (!Number.isInteger(PORT) || PORT < 1 || PORT > 65535) {
  throw new Error("PORT must be an integer between 1 and 65535");
}
if (API_TOKEN.length < 32) {
  throw new Error("Set CRAFT_ANYTHING_API_TOKEN to a random secret of at least 32 characters");
}

const now = () => new Date().toISOString();
const json = (res, status, body) => {
  const payload = Buffer.from(JSON.stringify(body));
  res.writeHead(status, {
    "content-type": "application/json; charset=utf-8",
    "content-length": payload.length,
    "cache-control": "no-store",
    "x-content-type-options": "nosniff",
    "referrer-policy": "no-referrer",
    "content-security-policy": "default-src 'none'; frame-ancestors 'none'",
  });
  res.end(payload);
};
const envelope = (requestId, data) => ({ ok: true, request_id: requestId, data });
const failure = (requestId, code, message) => ({ ok: false, request_id: requestId, error: { code, message } });

function tokenMatches(candidate) {
  if (typeof candidate !== "string") return false;
  const a = Buffer.from(candidate);
  const b = Buffer.from(API_TOKEN);
  return a.length === b.length && crypto.timingSafeEqual(a, b);
}

async function loadStore() {
  await fs.mkdir(DATA_DIR, { recursive: true, mode: 0o700 });
  try {
    const raw = await fs.readFile(STORE_PATH, "utf8");
    const store = JSON.parse(raw);
    if (!store || store.version !== 1 || !Array.isArray(store.projects)) {
      throw new Error("Project store schema is invalid");
    }
    return store;
  } catch (err) {
    if (err && err.code === "ENOENT") return { version: 1, projects: [] };
    throw err;
  }
}

async function saveStore(store) {
  const tempPath = STORE_PATH + "." + crypto.randomBytes(6).toString("hex") + ".tmp";
  const serialized = JSON.stringify(store, null, 2);
  try {
    await fs.writeFile(tempPath, serialized, { encoding: "utf8", mode: 0o600, flag: "wx" });
    await fs.rename(tempPath, STORE_PATH);
  } catch (error) {
    await fs.rm(tempPath, { force: true }).catch(() => {});
    throw error;
  }
}

function readBody(req) {
  return new Promise((resolve, reject) => {
    let size = 0;
    let tooLarge = false;
    const chunks = [];
    req.on("data", chunk => {
      if (tooLarge) return;
      size += chunk.length;
      if (size > MAX_BODY_BYTES) {
        tooLarge = true;
        chunks.length = 0;
        reject(Object.assign(new Error("Request body exceeds 64 KiB limit"), { status: 413 }));
        return;
      }
      chunks.push(chunk);
    });
    req.on("end", () => {
      if (tooLarge) return;
      try {
        const text = Buffer.concat(chunks).toString("utf8");
        resolve(text ? JSON.parse(text) : {});
      } catch {
        reject(Object.assign(new Error("Request body must be valid JSON"), { status: 400 }));
      }
    });
    req.on("error", reject);
  });
}

function validName(value) {
  return typeof value === "string" && value.trim().length >= 1 && value.trim().length <= 80;
}
function validDescription(value) {
  return value === undefined || (typeof value === "string" && value.length <= 2000);
}

let store = null;
let mutationQueue = Promise.resolve();

function mutateStore(mutator) {
  const operation = mutationQueue.then(async () => {
    const next = {
      version: store.version,
      projects: store.projects.map(project => ({ ...project })),
    };
    const result = mutator(next);
    await saveStore(next);
    store = next;
    return result;
  });
  // Keep the queue usable after a failed transaction; the failed caller still receives its error.
  mutationQueue = operation.catch(() => {});
  return operation;
}

function apiError(status, code, message) {
  return Object.assign(new Error(message), { status, code });
}

const server = http.createServer(async (req, res) => {
  const requestId = "req_" + crypto.randomBytes(12).toString("hex");
  const origin = req.headers.origin;

  if (origin && origin !== ALLOWED_ORIGIN) {
    return json(res, 403, failure(requestId, "ORIGIN_DENIED", "Origin is not allowed"));
  }
  if (origin === ALLOWED_ORIGIN) {
    res.setHeader("access-control-allow-origin", ALLOWED_ORIGIN);
    res.setHeader("vary", "Origin");
    res.setHeader("access-control-allow-headers", "authorization, content-type");
    res.setHeader("access-control-allow-methods", "GET, POST, PATCH, DELETE, OPTIONS");
  }
  if (req.method === "OPTIONS") {
    res.writeHead(204, { "cache-control": "no-store" });
    return res.end();
  }

  if (!tokenMatches((req.headers.authorization || "").replace(/^Bearer\s+/i, ""))) {
    return json(res, 401, failure(requestId, "UNAUTHORIZED", "A valid bearer token is required"));
  }

  try {
    const url = new URL(req.url, "http://localhost");
    const segments = url.pathname.split("/").filter(Boolean);
    if (segments.length < 3 || segments[0] !== "api" || segments[1] !== "v1") {
      return json(res, 404, failure(requestId, "NOT_FOUND", "Route not found"));
    }

    if (req.method === "GET" && url.pathname === "/api/v1/capabilities") {
      return json(res, 200, envelope(requestId, {
        version: "1",
        deployment: "node-backend",
        capabilities: [
          { id: "projects.crud", mode: "backend", status: "available", requires_consent: true },
          { id: "local.analysis.binary", mode: "browser", status: "available", requires_consent: false },
          { id: "engine.ghidra", mode: "backend", status: "unavailable", requires_consent: true, reason: "Worker is not configured" },
        ],
      }));
    }

    if (url.pathname === "/api/v1/projects" && req.method === "GET") {
      const projects = store.projects.map(({ id, name, description, revision, created_at, updated_at }) =>
        ({ id, name, description, revision, created_at, updated_at }));
      return json(res, 200, envelope(requestId, { projects }));
    }

    if (url.pathname === "/api/v1/projects" && req.method === "POST") {
      const body = await readBody(req);
      if (!body || typeof body !== "object" || Array.isArray(body)
        || !validName(body.name) || !validDescription(body.description)) {
        return json(res, 422, failure(requestId, "VALIDATION_ERROR", "name is required (1–80 chars); description must be at most 2000 chars"));
      }
      const project = await mutateStore(next => {
        const timestamp = now();
        const created = {
          id: "prj_" + crypto.randomBytes(12).toString("hex"),
          name: body.name.trim(),
          description: (body.description || "").trim(),
          revision: 1,
          created_at: timestamp,
          updated_at: timestamp,
        };
        next.projects.push(created);
        return created;
      });
      return json(res, 201, envelope(requestId, { project }));
    }

    if (segments[2] === "projects" && segments.length === 4 && ID_RE.test(segments[3])) {
      const id = segments[3];

      if (req.method === "GET") {
        const project = store.projects.find(item => item.id === id);
        if (!project) return json(res, 404, failure(requestId, "PROJECT_NOT_FOUND", "Project not found"));
        return json(res, 200, envelope(requestId, { project }));
      }

      if (req.method === "PATCH") {
        const body = await readBody(req);
        if (!body || typeof body !== "object" || Array.isArray(body)) {
          throw apiError(422, "VALIDATION_ERROR", "Project update body must be a JSON object");
        }
        const project = await mutateStore(next => {
          const current = next.projects.find(item => item.id === id);
          if (!current) throw apiError(404, "PROJECT_NOT_FOUND", "Project not found");
          if (!Number.isInteger(body.revision) || body.revision !== current.revision) {
            throw apiError(409, "REVISION_CONFLICT", "Project revision mismatch; reload before editing");
          }
          if ((body.name !== undefined && !validName(body.name)) || !validDescription(body.description)) {
            throw apiError(422, "VALIDATION_ERROR", "Invalid name or description");
          }
          if (body.name !== undefined) current.name = body.name.trim();
          if (body.description !== undefined) current.description = body.description.trim();
          current.revision += 1;
          current.updated_at = now();
          return current;
        });
        return json(res, 200, envelope(requestId, { project }));
      }

      if (req.method === "DELETE") {
        await mutateStore(next => {
          const index = next.projects.findIndex(item => item.id === id);
          if (index < 0) throw apiError(404, "PROJECT_NOT_FOUND", "Project not found");
          next.projects.splice(index, 1);
        });
        return json(res, 200, envelope(requestId, { deleted: true, id }));
      }
    }

    return json(res, 404, failure(requestId, "NOT_FOUND", "Route not found"));
  } catch (err) {
    const status = Number.isInteger(err && err.status) ? err.status : 500;
    if (status >= 500) console.error("Request failed", requestId, err && err.message);
    const code = err && typeof err.code === "string"
      ? err.code
      : status === 500 ? "INTERNAL_ERROR" : status === 413 ? "PAYLOAD_TOO_LARGE" : "BAD_REQUEST";
    return json(res, status, failure(requestId, code,
      status === 500 ? "The server could not complete the request" : err.message));
  }
});

loadStore().then(initial => {
  store = initial;
  server.listen(PORT, HOST, () => {
    console.log(`Craft Anything API listening on http://${HOST}:${PORT}`);
  });
}).catch(err => {
  console.error("Failed to load project store:", err.message);
  process.exitCode = 1;
});

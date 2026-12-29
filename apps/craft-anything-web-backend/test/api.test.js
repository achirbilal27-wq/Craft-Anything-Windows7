const { before, after, test } = require("node:test");
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const crypto = require("node:crypto");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const net = require("node:net");

let server;
let dataDir;
let base;
let token;
let allowedOrigin;

async function reservePort() {
  const probe = net.createServer();
  await new Promise((resolve, reject) => {
    probe.once("error", reject);
    probe.listen(0, "127.0.0.1", resolve);
  });
  const port = probe.address().port;
  await new Promise((resolve, reject) => probe.close(error => error ? reject(error) : resolve()));
  return port;
}

async function startServer(port) {
  const serverPath = path.join(__dirname, "..", "server.js");
  server = spawn(process.execPath, [serverPath], {
    cwd: path.join(__dirname, ".."),
    env: {
      ...process.env,
      HOST: "127.0.0.1",
      PORT: String(port),
      CRAFT_ANYTHING_API_TOKEN: token,
      CRAFT_ANYTHING_DATA_DIR: dataDir,
      CRAFT_ANYTHING_ALLOWED_ORIGIN: allowedOrigin,
    },
    stdio: ["ignore", "ignore", "pipe"],
  });
  let stderr = "";
  server.stderr.setEncoding("utf8");
  server.stderr.on("data", chunk => { stderr += chunk; });
  base = `http://127.0.0.1:${port}`;

  for (let attempt = 0; attempt < 60; attempt += 1) {
    if (server.exitCode !== null) throw new Error(`Backend exited during startup: ${stderr}`);
    try {
      const response = await fetch(base + "/api/v1/capabilities", {
        headers: { authorization: `Bearer ${token}` },
      });
      if (response.status === 200) return;
    } catch {
      // The listener may not be ready yet.
    }
    await new Promise(resolve => setTimeout(resolve, 100));
  }
  server.kill();
  throw new Error(`Backend did not become ready: ${stderr}`);
}

before(async () => {
  token = crypto.randomBytes(32).toString("hex");
  dataDir = await fs.mkdtemp(path.join(os.tmpdir(), "craft-anything-api-"));
  allowedOrigin = "http://127.0.0.1:8771";
  await startServer(await reservePort());
});

after(async () => {
  if (server && server.exitCode === null) {
    server.kill();
    await new Promise(resolve => server.once("exit", resolve));
  }
  if (dataDir) await fs.rm(dataDir, { recursive: true, force: true });
});

async function request(route, options = {}) {
  const response = await fetch(base + route, {
    ...options,
    headers: {
      authorization: `Bearer ${token}`,
      "content-type": "application/json",
      ...(options.headers || {}),
    },
  });
  let body;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  return { status: response.status, headers: response.headers, body };
}

test("rejects missing and invalid bearer tokens", async () => {
  const missing = await fetch(base + "/api/v1/projects");
  assert.equal(missing.status, 401);
  assert.equal((await missing.json()).error.code, "UNAUTHORIZED");

  const invalid = await fetch(base + "/api/v1/projects", {
    headers: { authorization: "Bearer incorrect-token" },
  });
  assert.equal(invalid.status, 401);
});

test("enforces exact CORS origin and handles preflight", async () => {
  const denied = await fetch(base + "/api/v1/capabilities", {
    headers: { origin: "https://not-allowed.example" },
  });
  assert.equal(denied.status, 403);
  assert.equal((await denied.json()).error.code, "ORIGIN_DENIED");

  const preflight = await fetch(base + "/api/v1/projects", {
    method: "OPTIONS",
    headers: {
      origin: allowedOrigin,
      "access-control-request-method": "POST",
      "access-control-request-headers": "authorization,content-type",
    },
  });
  assert.equal(preflight.status, 204);
  assert.equal(preflight.headers.get("access-control-allow-origin"), allowedOrigin);
});

test("rejects oversized JSON bodies without dropping the HTTP connection", async () => {
  const oversized = await request("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify({ name: "x".repeat(70 * 1024) }),
  });
  assert.equal(oversized.status, 413);
  assert.equal(oversized.body.ok, false);
  assert.equal(oversized.body.error.code, "PAYLOAD_TOO_LARGE");
});

test("capabilities report only implemented and unavailable handlers", async () => {
  const { status, body } = await request("/api/v1/capabilities");
  assert.equal(status, 200);
  assert.equal(body.ok, true);
  assert.equal(body.data.deployment, "node-backend");
  assert.ok(body.data.capabilities.some(item => item.id === "projects.crud" && item.status === "available"));
  assert.ok(body.data.capabilities.some(item => item.id === "engine.ghidra" && item.status === "unavailable"));
});

test("project CRUD validates fields, IDs and optimistic revisions", async () => {
  const invalid = await request("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify({ name: "" }),
  });
  assert.equal(invalid.status, 422);
  assert.equal(invalid.body.error.code, "VALIDATION_ERROR");

  for (const body of ["null", "[]", "\"not-an-object\""]) {
    const invalidShape = await request("/api/v1/projects", {
      method: "POST",
      body,
    });
    assert.equal(invalidShape.status, 422);
    assert.equal(invalidShape.body.error.code, "VALIDATION_ERROR");
  }

  const created = await request("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify({ name: "API smoke project", description: "test record" }),
  });
  assert.equal(created.status, 201);
  assert.equal(created.body.ok, true);
  const project = created.body.data.project;
  assert.match(project.id, /^prj_[a-f0-9]{24}$/);
  assert.equal(project.revision, 1);

  const invalidId = await request("/api/v1/projects/not-a-project-id");
  assert.equal(invalidId.status, 404);

  const fetched = await request(`/api/v1/projects/${project.id}`);
  assert.equal(fetched.status, 200);
  assert.equal(fetched.body.data.project.name, "API smoke project");

  const conflict = await request(`/api/v1/projects/${project.id}`, {
    method: "PATCH",
    body: JSON.stringify({ revision: 99, name: "Wrong revision" }),
  });
  assert.equal(conflict.status, 409);
  assert.equal(conflict.body.error.code, "REVISION_CONFLICT");

  const invalidShape = await request(`/api/v1/projects/${project.id}`, {
    method: "PATCH",
    body: "null",
  });
  assert.equal(invalidShape.status, 422);
  assert.equal(invalidShape.body.error.code, "VALIDATION_ERROR");

  const updated = await request(`/api/v1/projects/${project.id}`, {
    method: "PATCH",
    body: JSON.stringify({ revision: 1, name: "Updated smoke project" }),
  });
  assert.equal(updated.status, 200);
  assert.equal(updated.body.data.project.revision, 2);
  assert.equal(updated.body.data.project.name, "Updated smoke project");

  const listed = await request("/api/v1/projects");
  assert.equal(listed.status, 200);
  assert.ok(listed.body.data.projects.some(item => item.id === project.id));

  const deleted = await request(`/api/v1/projects/${project.id}`, { method: "DELETE" });
  assert.equal(deleted.status, 200);
  const missing = await request(`/api/v1/projects/${project.id}`);
  assert.equal(missing.status, 404);
});

test("serializes concurrent edits so only one matching revision can commit", async () => {
  const created = await request("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify({ name: "Concurrent edit project" }),
  });
  assert.equal(created.status, 201);
  const id = created.body.data.project.id;

  const results = await Promise.all([
    request(`/api/v1/projects/${id}`, {
      method: "PATCH",
      body: JSON.stringify({ revision: 1, name: "First concurrent edit" }),
    }),
    request(`/api/v1/projects/${id}`, {
      method: "PATCH",
      body: JSON.stringify({ revision: 1, name: "Second concurrent edit" }),
    }),
  ]);

  assert.deepEqual(results.map(result => result.status).sort(), [200, 409]);
  const current = await request(`/api/v1/projects/${id}`);
  assert.equal(current.status, 200);
  assert.equal(current.body.data.project.revision, 2);
  assert.ok(["First concurrent edit", "Second concurrent edit"].includes(current.body.data.project.name));
});

const { test } = require("node:test");
const assert = require("node:assert/strict");

const BASE = process.env.CRAFT_ANYTHING_TEST_URL || "http://127.0.0.1:8787";
const TOKEN = process.env.CRAFT_ANYTHING_API_TOKEN;
if (!TOKEN || TOKEN.length < 32) throw new Error("Set CRAFT_ANYTHING_API_TOKEN (minimum 32 chars) before running smoke tests");
const headers = { authorization: `Bearer ${TOKEN}`, "content-type": "application/json" };
async function request(route, options = {}) {
  const response = await fetch(BASE + route, { ...options, headers: { ...headers, ...(options.headers || {}) } });
  return { status: response.status, body: await response.json() };
}

test("rejects missing bearer token", async () => {
  const response = await fetch(BASE + "/api/v1/projects");
  assert.equal(response.status, 401);
  const body = await response.json();
  assert.equal(body.ok, false);
  assert.equal(body.error.code, "UNAUTHORIZED");
});

test("capabilities endpoint reports project CRUD availability", async () => {
  const { status, body } = await request("/api/v1/capabilities");
  assert.equal(status, 200);
  assert.equal(body.ok, true);
  assert.equal(body.data.deployment, "node-backend");
  assert.ok(body.data.capabilities.some(item => item.id === "projects.crud" && item.status === "available"));
});

test("project CRUD validates fields and optimistic revision", async t => {
  const invalid = await request("/api/v1/projects", { method: "POST", body: JSON.stringify({ name: "" }) });
  assert.equal(invalid.status, 422);
  const created = await request("/api/v1/projects", { method: "POST", body: JSON.stringify({ name: "API smoke project", description: "test record" }) });
  assert.equal(created.status, 201);
  const project = created.body.data.project;
  assert.match(project.id, /^prj_[a-f0-9]{24}$/);
  assert.equal(project.revision, 1);
  t.after(async () => {
    const deleted = await request(`/api/v1/projects/${project.id}`, { method: "DELETE" });
    assert.equal(deleted.status, 200);
  });
  const fetched = await request(`/api/v1/projects/${project.id}`);
  assert.equal(fetched.status, 200);
  assert.equal(fetched.body.data.project.name, "API smoke project");
  const conflict = await request(`/api/v1/projects/${project.id}`, { method: "PATCH", body: JSON.stringify({ revision: 99, name: "Wrong revision" }) });
  assert.equal(conflict.status, 409);
  assert.equal(conflict.body.error.code, "REVISION_CONFLICT");
  const updated = await request(`/api/v1/projects/${project.id}`, { method: "PATCH", body: JSON.stringify({ revision: 1, name: "Updated smoke project" }) });
  assert.equal(updated.status, 200);
  assert.equal(updated.body.data.project.revision, 2);
  assert.equal(updated.body.data.project.name, "Updated smoke project");
  const listed = await request("/api/v1/projects");
  assert.equal(listed.status, 200);
  assert.ok(listed.body.data.projects.some(item => item.id === project.id));
});

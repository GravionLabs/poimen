import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { allows, asker, MAX_HOSTS } from "./denials.mjs";

function scratch(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "srt-denials-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const denials = path.join(dir, "denials.jsonl");
  const config = path.join(dir, "config.json");
  const lines = () =>
    fs.existsSync(denials)
      ? fs.readFileSync(denials, "utf8").trim().split("\n").map(JSON.parse)
      : [];
  return { denials, config, lines };
}

test("a host is covered by its name, a wildcard of its domain and its port", () => {
  const patterns = ["api.anthropic.com", "*.githubcopilot.com", "git.corp:8443", "[::1]:80"];
  assert.ok(allows(patterns, "api.anthropic.com", 443));
  assert.ok(allows(patterns, "a.githubcopilot.com", 443));
  assert.ok(allows(patterns, "git.corp", 8443));
  assert.ok(allows(patterns, "::1", 80));
  for (const [host, port] of [
    ["githubcopilot.com", 443],
    ["evilgithubcopilot.com", 443],
    ["api.anthropic.com.evil.com", 443],
    ["git.corp", 443],
  ]) {
    assert.ok(!allows(patterns, host, port), `${host}:${port}`);
  }
});

test("a refused host is one line, once per host and port", async (t) => {
  const { denials, lines } = scratch(t);
  const ask = asker({ POIMEN_SRT_DENIALS: denials });
  for (const [host, port] of [
    ["Evil.test.", 443],
    ["evil.test", 443],
    ["evil.test", 80],
    ["a\nb", 443],
  ]) {
    assert.equal(await ask({ host, port }), false);
  }
  assert.deepEqual(lines(), [
    { denied: "evil.test", port: 443 },
    { denied: "evil.test", port: 80 },
  ]);
});

test("a host the user added passes from the next request on", async (t) => {
  const { denials, config, lines } = scratch(t);
  const ask = asker({ POIMEN_SRT_DENIALS: denials, POIMEN_SRT_USER_HOSTS: config });
  assert.equal(await ask({ host: "git.corp", port: 443 }), false);
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["git.corp"] } }));
  assert.equal(await ask({ host: "git.corp", port: 443 }), true);
  assert.equal(lines().length, 1);
});

test("without the user's hosts file, as in offline, nothing is added", async (t) => {
  const { config } = scratch(t);
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["git.corp"] } }));
  assert.equal(await asker({})({ host: "git.corp", port: 443 }), false);
});

test("ever new hosts fill the file no further", async (t) => {
  const { denials, lines } = scratch(t);
  const ask = asker({ POIMEN_SRT_DENIALS: denials });
  for (let i = 0; i < MAX_HOSTS + 5; i++) await ask({ host: `h${i}.test`, port: 443 });
  assert.equal(lines().length, MAX_HOSTS);
});

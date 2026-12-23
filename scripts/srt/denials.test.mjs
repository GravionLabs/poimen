import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { allows, asker, hostEntry, MAX_HOSTS, tunnel } from "./denials.mjs";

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
  const patterns = ["api.anthropic.com", "*.githubcopilot.com", "git.corp.example:8443"];
  assert.ok(allows(patterns, "api.anthropic.com", 443));
  assert.ok(allows(patterns, "a.githubcopilot.com", 443));
  assert.ok(allows(patterns, "git.corp.example", 8443));
  for (const [host, port] of [
    ["githubcopilot.com", 443],
    ["evilgithubcopilot.com", 443],
    ["api.anthropic.com.evil.com", 443],
    ["git.corp.example", 443],
  ]) {
    assert.ok(!allows(patterns, host, port), `${host}:${port}`);
  }
});

test("the shared table of entries", () => {
  const table = JSON.parse(fs.readFileSync(new URL("host-entries.json", import.meta.url), "utf8"));
  for (const [entry, canonical] of table.valid) {
    const got = hostEntry(entry);
    const port = got?.port === undefined ? "" : `:${got.port}`;
    assert.equal(got && `${got.wildcard ? "*." : ""}${got.name}${port}`, canonical, entry);
  }
  for (const entry of table.invalid) assert.equal(hostEntry(entry), null, entry);
});

test("an entry that is too broad or no host name lets nothing through", async (t) => {
  const { config } = scratch(t);
  const hosts = ["*.com", "localhost", "127.0.0.1", "::1", "nodot"];
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts } }));
  const ask = asker({ POIMEN_SRT_USER_HOSTS: config });
  for (const host of ["evil.com", "localhost", "127.0.0.1", "::1", "nodot"]) {
    assert.equal(await ask({ host, port: 443 }), false, host);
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
  assert.equal(await ask({ host: "git.corp.example", port: 443 }), false);
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["git.corp.example"] } }));
  assert.equal(await ask({ host: "git.corp.example", port: 443 }), true);
  assert.equal(lines().length, 1);
});

test("only a host the user's list allows is reported as allowed", async (t) => {
  const { config } = scratch(t);
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["*.corp.example"] } }));
  const seen = [];
  const ask = asker({ POIMEN_SRT_USER_HOSTS: config }, (host) => seen.push(host));
  assert.equal(await ask({ host: "Git.Corp.Example.", port: 443 }), true);
  assert.equal(await ask({ host: "other.example", port: 443 }), false);
  assert.deepEqual(seen, ["git.corp.example"]);
});

/** A `SandboxManager` with the settings `config`, which keeps what it is given. */
function manager(config) {
  const m = { config, updates: 0 };
  m.getConfig = () => m.config;
  m.updateConfig = (next) => {
    m.config = next;
    m.updates += 1;
  };
  return m;
}

test("a host allowed while the sandbox runs is not TLS-terminated", () => {
  const m = manager({
    network: {
      allowedDomains: ["api.example.com"],
      tlsTerminate: { excludeDomains: ["github.com"] },
    },
    filesystem: { allowWrite: ["/w"] },
  });
  tunnel(m, "git.corp.example");
  tunnel(m, "git.corp.example");
  assert.deepEqual(m.config, {
    network: {
      allowedDomains: ["api.example.com"],
      tlsTerminate: { excludeDomains: ["github.com", "git.corp.example"] },
    },
    filesystem: { allowWrite: ["/w"] },
  });
  assert.equal(m.updates, 1);

  const first = manager({ network: { allowedDomains: [], tlsTerminate: {} } });
  tunnel(first, "git.corp.example");
  assert.deepEqual(first.config.network.tlsTerminate, { excludeDomains: ["git.corp.example"] });
});

test("without TLS termination, as without secrets, the settings stay", () => {
  const m = manager({ network: { allowedDomains: ["api.example.com"] } });
  tunnel(m, "git.corp.example");
  assert.equal(m.updates, 0);
  const none = manager(undefined);
  tunnel(none, "git.corp.example");
  assert.equal(none.updates, 0);
});

test("without the user's hosts file, as in offline, nothing is added", async (t) => {
  const { config } = scratch(t);
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["git.corp.example"] } }));
  assert.equal(await asker({})({ host: "git.corp.example", port: 443 }), false);
});

test("ever new hosts fill the file no further", async (t) => {
  const { denials, lines } = scratch(t);
  const ask = asker({ POIMEN_SRT_DENIALS: denials });
  for (let i = 0; i < MAX_HOSTS + 5; i++) await ask({ host: `h${i}.test`, port: 443 });
  assert.equal(lines().length, MAX_HOSTS);
});

test("a commented config file gives its hosts, a // inside a string stays", async (t) => {
  const { config } = scratch(t);
  fs.writeFileSync(
    config,
    `{
  // mine
  "relay": { "url": "https://relay.example/*x*/" }, /* one
  "sandbox": { "hosts": ["off.corp.example"] }, */
  "sandbox": { "hosts": [ /* git */ "git.corp.example" // "no.corp.example"
  ] }
}
// end`,
  );
  const ask = asker({ POIMEN_SRT_USER_HOSTS: config });
  assert.equal(await ask({ host: "git.corp.example", port: 443 }), true);
  assert.equal(await ask({ host: "no.corp.example", port: 443 }), false);
  assert.equal(await ask({ host: "off.corp.example", port: 443 }), false);
});

test("a file with an unterminated comment gives no hosts", async (t) => {
  const { config } = scratch(t);
  fs.writeFileSync(config, `{ "sandbox": { "hosts": ["git.corp.example"] } } /* open`);
  const ask = asker({ POIMEN_SRT_USER_HOSTS: config });
  assert.equal(await ask({ host: "git.corp.example", port: 443 }), false);
});

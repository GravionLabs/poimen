// The entry in a real sandbox: an upgrade of @anthropic-ai/sandbox-runtime, whose library API is not documented as
// stable, fails here. Needs what the sandbox needs (bubblewrap, socat, ripgrep on Linux; curl); without it the test
// is skipped, unless POIMEN_REQUIRE_SANDBOX=1 (CI).
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const entry = path.join(path.dirname(fileURLToPath(import.meta.url)), "entry.mjs");

function missing() {
  if (process.platform === "win32") return "no sandbox on Windows";
  const programs = process.platform === "linux" ? ["bwrap", "socat", "rg", "curl"] : ["curl"];
  const gone = programs.filter(
    (p) => spawnSync(p, ["--version"]).error || (p === "socat" && spawnSync(p, ["-V"]).error),
  );
  return gone.length ? `missing ${gone.join(", ")}` : false;
}

const skip = process.env.POIMEN_REQUIRE_SANDBOX === "1" ? false : missing();

test("a refused host is answered 403 and written; the user's host is not", { skip }, (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "srt-entry-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const settings = path.join(dir, "settings.json");
  const denials = path.join(dir, "denials.jsonl");
  const config = path.join(dir, "config.json");
  fs.writeFileSync(
    settings,
    JSON.stringify({
      // As poimen on Linux: without it seccomp needs a user namespace Ubuntu restricts.
      network: { allowedDomains: ["listed.invalid"], deniedDomains: [], allowAllUnixSockets: true },
      filesystem: { denyRead: [], allowWrite: [], denyWrite: [] },
    }),
  );
  fs.writeFileSync(config, JSON.stringify({ sandbox: { hosts: ["user.invalid"] } }));
  const curl = "curl -s -m 20 -o /dev/null -w '%{http_code} '";
  const script = `${curl} http://denied.invalid/; ${curl} http://user.invalid/; echo "[$POIMEN_SRT_DENIALS]"`;
  const out = execFileSync(
    process.execPath,
    [entry, "--settings", settings, "--", "sh", "-c", script],
    {
      encoding: "utf8",
      env: { ...process.env, POIMEN_SRT_DENIALS: denials, POIMEN_SRT_USER_HOSTS: config },
    },
  );
  const [refused, user, variable] = out.trim().split(" ");
  assert.equal(refused, "403");
  // Passed the filter; the name does not resolve.
  assert.notEqual(user, "403");
  assert.equal(variable, "[]", "the command does not learn the file");
  assert.equal(fs.readFileSync(denials, "utf8"), '{"denied":"denied.invalid","port":80}\n');
});

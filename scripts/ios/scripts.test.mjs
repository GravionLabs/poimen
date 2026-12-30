import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { after, test } from "node:test";

// The command lines of scripts/ios. The Apple tools are stubs, so no Mac is needed.
const root = resolve(import.meta.dirname, "../..");
const dirs = [];
after(() => dirs.forEach((dir) => rmSync(dir, { recursive: true, force: true })));

function temp() {
  const dir = mkdtempSync(join(tmpdir(), "poimen-ios-"));
  dirs.push(dir);
  return dir;
}

function write(file, text, mode) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
  if (mode) chmodSync(file, mode);
}

function run(command, args, env = {}) {
  const result = spawnSync(command, args, {
    encoding: "utf8",
    env: { PATH: process.env.PATH, ...env },
  });
  return { status: result.status, stdout: result.stdout, output: result.stdout + result.stderr };
}

const PLIST = "mobile/src-tauri/gen/apple/poimen-mobile_iOS/Info.plist";
const CONFIG = "mobile/src-tauri/tauri.conf.json";

test("set-version writes the three numbers and the build into the plist and the config", () => {
  const dir = temp();
  for (const file of [PLIST, CONFIG, "scripts/ios/set-version.mjs"]) {
    mkdirSync(dirname(join(dir, file)), { recursive: true });
    cpSync(join(root, file), join(dir, file));
  }
  const script = join(dir, "scripts/ios/set-version.mjs");

  assert.notEqual(run(process.execPath, [script, "1.2", "7"]).status, 0);
  assert.notEqual(run(process.execPath, [script, "1.2.3", "0"]).status, 0);
  assert.equal(run(process.execPath, [script, "1.2.3-rc.4", "7"]).status, 0);

  const plist = readFileSync(join(dir, PLIST), "utf8");
  assert.match(plist, /<key>CFBundleShortVersionString<\/key>\s*<string>1\.2\.3<\/string>/);
  assert.match(plist, /<key>CFBundleVersion<\/key>\s*<string>7<\/string>/);
  const config = JSON.parse(readFileSync(join(dir, CONFIG), "utf8"));
  assert.equal(config.version, "1.2.3");
  assert.equal(config.bundle.iOS.bundleVersion, "7");
});

test("export-options takes only a team id and writes an export without upload", () => {
  const file = join(temp(), "ExportOptions.plist");
  const script = join(root, "scripts/ios/export-options.mjs");
  assert.notEqual(run(process.execPath, [script, "<evil>", file]).status, 0);
  assert.equal(run(process.execPath, [script, "ABCDE12345", file]).status, 0);
  assert.match(readFileSync(file, "utf8"), /<key>destination<\/key>\s*<string>export<\/string>/);
});

/** A folder with stubs of the Apple tools for PATH. */
function stubs() {
  const bin = temp();
  write(join(bin, "security"), "#!/bin/sh\nexit 0\n", 0o755);
  // The export writes a file as IPA; `-dvv` answers with the signer of STUB_AUTHORITY.
  write(
    join(bin, "codesign"),
    '#!/bin/sh\n[ "$1" = -dvv ] && echo "Authority=$STUB_AUTHORITY"\nexit 0\n',
    0o755,
  );
  write(
    join(bin, "xcodebuild"),
    '#!/bin/sh\nwhile [ $# -gt 0 ]; do [ "$1" = -exportPath ] && out="$2"; shift; done\necho ipa > "$out/poimen.ipa"\n',
    0o755,
  );
  write(join(bin, "unzip"), '#!/bin/sh\nmkdir -p "$4/Payload/poimen.app"\n', 0o755);
  write(
    join(bin, "plutil"),
    '#!/bin/sh\ncase "$2" in CFBundleVersion) echo 7 ;; *) echo 1.2.3 ;; esac\n',
    0o755,
  );
  return bin;
}

const KEYS = {
  IOS_ASC_KEY_ID: "KEYID12345",
  IOS_ASC_ISSUER_ID: "issuer-uuid",
  IOS_ASC_KEY_CONTENT: "-----BEGIN PRIVATE KEY-----\nc2VjcmV0\n-----END PRIVATE KEY-----",
  APPLE_TEAM_ID: "ABCDE12345",
};

function exportIpa(authority) {
  const dir = temp();
  mkdirSync(join(dir, "a.xcarchive/Products/Applications/poimen.app"), { recursive: true });
  return run(
    "bash",
    [join(root, "scripts/ios/export.sh"), join(dir, "a.xcarchive"), join(dir, "out")],
    {
      ...KEYS,
      PATH: `${stubs()}:${process.env.PATH}`,
      STUB_AUTHORITY: authority,
    },
  );
}

test("export names the secrets that are missing", () => {
  const result = run("bash", [join(root, "scripts/ios/export.sh")]);
  assert.notEqual(result.status, 0);
  assert.match(
    result.output,
    /not set: IOS_ASC_KEY_ID IOS_ASC_ISSUER_ID IOS_ASC_KEY_CONTENT APPLE_TEAM_ID/,
  );
});

test("export accepts a distribution signature and prints no secret", () => {
  const result = exportIpa("Apple Distribution: Someone");
  assert.equal(result.status, 0, result.output);
  assert.match(result.output, /Exported poimen 1\.2\.3 \(7\)/);
  for (const secret of [
    KEYS.IOS_ASC_KEY_ID,
    KEYS.IOS_ASC_ISSUER_ID,
    KEYS.APPLE_TEAM_ID,
    "c2VjcmV0",
  ]) {
    assert.ok(!result.output.includes(secret), secret);
  }
});

test("export refuses an IPA signed for development", () => {
  const result = exportIpa("Apple Development: Someone");
  assert.notEqual(result.status, 0);
  assert.match(result.output, /not signed for distribution/);
});

test("keychain.sh names the missing secrets, refuses bad base64 and leaves nothing behind", () => {
  const script = join(root, "scripts/ios/keychain.sh");
  const dir = join(temp(), "signing");
  const env = { PATH: `${stubs()}:${process.env.PATH}` };
  const missing = run("bash", [script, "create", dir], env);
  assert.match(
    missing.output,
    /not set: IOS_DISTRIBUTION_P12_BASE64 IOS_DISTRIBUTION_P12_PASSWORD IOS_PROFILE_PHONE_BASE64/,
  );

  const bad = run("bash", [script, "create", dir], {
    ...env,
    IOS_DISTRIBUTION_P12_BASE64: "AAAA",
    IOS_DISTRIBUTION_P12_PASSWORD: "pw",
    IOS_PROFILE_PHONE_BASE64: "not base64!",
  });
  assert.match(bad.output, /IOS_PROFILE_PHONE_BASE64 is not base64/);
  assert.ok(!existsSync(dir));
  assert.equal(run("bash", [script, "delete", dir], env).status, 0);
});

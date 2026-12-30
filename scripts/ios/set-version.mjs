// Writes the version of a TestFlight build into the phone app (mobile/README.md, "TestFlight").
// Usage: set-version.mjs <semver> <build>
// A pre-release label is cut off: App Store Connect takes three numbers only.
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

const root = resolve(import.meta.dirname, "../..");
const plists = ["mobile/src-tauri/gen/apple/poimen-mobile_iOS/Info.plist"];
const tauriConfig = "mobile/src-tauri/tauri.conf.json";

function fail(message) {
  console.error(message);
  process.exit(1);
}

function setString(file, text, key, value) {
  const pattern = new RegExp(`(<key>${key}</key>\\s*<string>)[^<]*(</string>)`, "g");
  if (text.match(pattern)?.length !== 1) fail(`${file}: ${key} is not there exactly once`);
  return text.replace(pattern, (_match, before, after) => before + value + after);
}

const [semver = "", build = "", ...rest] = process.argv.slice(2);
if (rest.length > 0) fail("usage: set-version.mjs <semver> <build>");
const number = "(?:0|[1-9]\\d*)";
const version = new RegExp(
  `^(${number}\\.${number}\\.${number})(?:-[0-9A-Za-z.-]+)?(?:\\+[0-9A-Za-z.-]+)?$`,
).exec(semver)?.[1];
if (!version) fail(`not a version with three numbers: "${semver}"`);
if (!/^[1-9]\d*$/.test(build)) fail(`not a positive integer as build number: "${build}"`);

// Everything is read and replaced before the first file is written.
const outputs = plists.map((file) => {
  let text = readFileSync(resolve(root, file), "utf8");
  text = setString(file, text, "CFBundleShortVersionString", version);
  return [file, setString(file, text, "CFBundleVersion", build)];
});

const config = JSON.parse(readFileSync(resolve(root, tauriConfig), "utf8"));
// `tauri ios build` writes `version` over the CFBundleShortVersionString of the app.
config.version = version;
config.bundle.iOS = { ...config.bundle.iOS, bundleVersion: build };
outputs.push([tauriConfig, `${JSON.stringify(config, null, 2)}\n`]);

for (const [file, text] of outputs) writeFileSync(resolve(root, file), text);
console.log(`iOS version ${version} (${build})`);

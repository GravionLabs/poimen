import { describe, expect, it } from "vitest";
import { detectPlatform, LATEST_URL, PLATFORMS, resolveDownloads, type ReleaseAsset } from "../downloads";

const base = "https://github.com/GravionLabs/poimen/releases/download/v1.2.3/";
const names = [
  "poimen_1.2.3_amd64.AppImage",
  "poimen_1.2.3_amd64.deb",
  "poimen-1.2.3-1.x86_64.rpm",
  "poimen_1.2.3_aarch64.dmg",
  "poimen_1.2.3_x64_en-US.msi",
  "poimen_1.2.3_x64-setup.exe",
];
const assets: ReleaseAsset[] = names.map((name) => ({ name, browser_download_url: base + name }));
const platform = (id: string) => PLATFORMS.find((p) => p.id === id)!;

describe("resolveDownloads", () => {
  it("picks the installers of each platform from the asset names", () => {
    expect(resolveDownloads(platform("linux"), assets).map((d) => d.url)).toEqual([
      base + "poimen_1.2.3_amd64.AppImage",
      base + "poimen_1.2.3_amd64.deb",
      base + "poimen-1.2.3-1.x86_64.rpm",
    ]);
    expect(resolveDownloads(platform("macos"), assets).map((d) => d.url)).toEqual([base + "poimen_1.2.3_aarch64.dmg"]);
    expect(resolveDownloads(platform("windows"), assets).map((d) => d.url)).toEqual([
      base + "poimen_1.2.3_x64-setup.exe",
      base + "poimen_1.2.3_x64_en-US.msi",
    ]);
  });

  it("falls back to the latest release page without assets (not loaded, API failure)", () => {
    const links = resolveDownloads(platform("macos"), []);
    expect(links).toEqual([{ label: ".dmg", url: LATEST_URL, direct: false }]);
  });

  it("does not offer an Intel macOS dmg as the arm64 build", () => {
    const intel = [{ name: "poimen_1.2.3_x64.dmg", browser_download_url: base + "x" }];
    expect(resolveDownloads(platform("macos"), intel)[0].direct).toBe(false);
  });
});

// The asset names of the real release v0.76.2, in API order (CLI, server, relay and srt packages and signatures included).
const RELEASE_V0_76_2 = [
  "latest.json",
  "poimen-0.76.2-1.x86_64.rpm",
  "poimen-0.76.2-1.x86_64.rpm.sig",
  "poimen-0.76.2-aarch64-apple-darwin.tar.gz",
  "poimen-0.76.2-aarch64-unknown-linux-musl.tar.gz",
  "poimen-0.76.2-x86_64-pc-windows-msvc.zip",
  "poimen-0.76.2-x86_64-unknown-linux-musl.tar.gz",
  "poimen-cli-0.76.2-1.aarch64.rpm",
  "poimen-cli-0.76.2-1.x86_64.rpm",
  "poimen-cli_0.76.2_amd64.deb",
  "poimen-cli_0.76.2_arm64.deb",
  "poimen-relay-0.76.2-aarch64-unknown-linux-musl.tar.gz",
  "poimen-relay-0.76.2-x86_64-unknown-linux-musl.tar.gz",
  "poimen-server-0.76.2-aarch64-apple-darwin.tar.gz",
  "poimen-server-0.76.2-aarch64-unknown-linux-musl.tar.gz",
  "poimen-server-0.76.2-x86_64-unknown-linux-musl.tar.gz",
  "poimen_0.76.2_aarch64.dmg",
  "poimen_0.76.2_amd64.AppImage",
  "poimen_0.76.2_amd64.AppImage.sig",
  "poimen_0.76.2_amd64.deb",
  "poimen_0.76.2_amd64.deb.sig",
  "poimen_0.76.2_x64-setup.exe",
  "poimen_0.76.2_x64-setup.exe.sig",
  "poimen_0.76.2_x64_en-US.msi",
  "poimen_0.76.2_x64_en-US.msi.sig",
  "poimen_aarch64.app.tar.gz",
  "poimen_aarch64.app.tar.gz.sig",
  "sbom.spdx.json",
  "SHA256SUMS",
  "srt-linux-arm64.tar.gz",
  "srt-linux-x64.tar.gz",
  "srt-macos-arm64.tar.gz",
  "srt-macos-x64.tar.gz",
];

describe("resolveDownloads with the assets of a real release", () => {
  const releaseAssets = (names: string[]): ReleaseAsset[] =>
    names.map((name) => ({ name, browser_download_url: base + name }));
  const expected = {
    linux: [
      base + "poimen_0.76.2_amd64.AppImage",
      base + "poimen_0.76.2_amd64.deb",
      base + "poimen-0.76.2-1.x86_64.rpm",
    ],
    macos: [base + "poimen_0.76.2_aarch64.dmg"],
    windows: [base + "poimen_0.76.2_x64-setup.exe", base + "poimen_0.76.2_x64_en-US.msi"],
  };
  const urlsOf = (names: string[]) => ({
    linux: resolveDownloads(platform("linux"), releaseAssets(names)).map((d) => d.url),
    macos: resolveDownloads(platform("macos"), releaseAssets(names)).map((d) => d.url),
    windows: resolveDownloads(platform("windows"), releaseAssets(names)).map((d) => d.url),
  });

  it("links the app installers in API order, never the CLI, server or relay packages", () => {
    expect(urlsOf(RELEASE_V0_76_2)).toEqual(expected);
  });

  it("links the same app installers when the asset order is reversed", () => {
    expect(urlsOf([...RELEASE_V0_76_2].reverse())).toEqual(expected);
  });
});

describe("detectPlatform", () => {
  it.each([
    ["Mozilla/5.0 (Windows NT 10.0; Win64; x64)", "windows"],
    ["Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", "macos"],
    ["Mozilla/5.0 (X11; Linux x86_64)", "linux"],
    ["Mozilla/5.0 (Linux; Android 14)", undefined],
    ["", undefined],
  ])("%s", (ua, id) => {
    expect(detectPlatform(ua)).toBe(id);
  });
});

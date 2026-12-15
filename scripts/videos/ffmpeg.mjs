// ffmpeg for the videos (#2012): one recording becomes the webm, mp4 and gif of the site. Shared by the app
// tour and the console tape (#2013).
import { spawn, spawnSync } from "node:child_process";
import { join } from "node:path";

/** The width of the GIF in the README. */
export const GIF_WIDTH = 800;

/** Throws a message that names the fix when `ffmpeg` is not on `PATH`; call it before any work starts. */
export function requireFfmpeg() {
  const probe = spawnSync("ffmpeg", ["-version"], { stdio: "ignore" });
  if (probe.error || probe.status !== 0) {
    throw new Error(
      "ffmpeg is not on PATH: the videos need it to encode webm, mp4 and gif.\n" +
        "Install it (apt install ffmpeg, brew install ffmpeg, winget install ffmpeg) and run again.",
    );
  }
}

function ffmpeg(args) {
  return new Promise((done, fail) => {
    const p = spawn("ffmpeg", ["-hide_banner", "-loglevel", "error", "-y", ...args], {
      stdio: ["ignore", "inherit", "inherit"],
    });
    p.on("error", fail);
    p.on("exit", (code) => (code === 0 ? done() : fail(new Error(`ffmpeg exited with ${code}`))));
  });
}

/**
 * Encodes `input` into `<outDir>/<name>.webm`, `.mp4` and `.gif`, from `start` seconds on (the blank frames
 * before the page showed anything are cut). Resolves with the three paths.
 */
export async function encodeAll(input, outDir, name, start = 0) {
  const cut = ["-ss", start.toFixed(2), "-i", input, "-an"];
  const webm = join(outDir, `${name}.webm`);
  const mp4 = join(outDir, `${name}.mp4`);
  const gif = join(outDir, `${name}.gif`);
  await ffmpeg([...cut, "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "40", "-row-mt", "1", webm]);
  await ffmpeg([
    ...cut,
    "-c:v",
    "libx264",
    "-crf",
    "28",
    "-preset",
    "slow",
    "-pix_fmt",
    "yuv420p",
    "-movflags",
    "+faststart",
    mp4,
  ]);
  // One palette for the whole clip: the UI has few colors, and a shared palette keeps frames from flickering.
  await ffmpeg([
    ...cut,
    "-vf",
    `fps=10,scale=${GIF_WIDTH}:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle`,
    gif,
  ]);
  return [webm, mp4, gif];
}

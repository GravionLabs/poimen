import { existsSync } from "node:fs";

/** The formats a rendered video is written in, in the order the browser should try them. */
export const VIDEO_FORMATS = [
  { extension: "webm", type: "video/webm" },
  { extension: "mp4", type: "video/mp4" },
] as const;

export interface VideoSource {
  /** The file name below `public/videos/`. */
  file: string;
  type: string;
}

/**
 * The files of the video `name` that exist in `public/videos/`. The videos are rendered in the Pages
 * build and never committed, so a local build has none and shows the poster alone.
 */
export function videoSources(publicDir: URL, name: string): VideoSource[] {
  return VIDEO_FORMATS.map((f) => ({ file: `${name}.${f.extension}`, type: f.type })).filter((s) =>
    existsSync(new URL(`videos/${s.file}`, publicDir)),
  );
}

/** A video of a page: `public/videos/<name>.*` with its posters, files of `public/screenshots/`. */
export interface Clip {
  name: string;
  alt: string;
  /** The poster in the dark theme. */
  poster: string;
  /** The poster in the light theme; the script of `clip-video.ts` swaps it in. */
  light?: string | undefined;
}

const escape = (text: string) =>
  text.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

/**
 * The `<video class="clip-video">` of `clip` with its `sources`; `prefix` is the base without its
 * trailing slash. No `autoplay`: it ignores `prefers-reduced-motion`, the script of `clip-video.ts`
 * starts the video.
 */
export function clipVideoHtml(prefix: string, sources: VideoSource[], clip: Clip): string {
  const light = clip.light ? ` data-poster-light="${escape(`${prefix}/screenshots/${clip.light}`)}"` : "";
  const tags = sources.map((s) => `<source src="${escape(`${prefix}/videos/${s.file}`)}" type="${s.type}">`);
  return (
    `<video class="clip-video" muted loop playsinline preload="metadata" aria-label="${escape(clip.alt)}"` +
    ` poster="${escape(`${prefix}/screenshots/${clip.poster}`)}"${light}>${tags.join("")}</video>`
  );
}

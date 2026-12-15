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

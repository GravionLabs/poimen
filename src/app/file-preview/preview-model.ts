/** What `preview_read` (`src-tauri/src/file_preview.rs`) sends for one file. */
export type FilePreviewData =
  | { state: "text"; text: string; size: number; hash: string }
  | { state: "image"; mime: string; data: string; size: number }
  | { state: "binary"; size: number }
  | { state: "too_large"; size: number; limit: number };

/** The `file-preview` event: the file at `path` changed. */
export interface PreviewChanged {
  path: string;
}

/** Whether the file is rendered as Markdown (with a toggle to the source). */
export function isMarkdown(path: string): boolean {
  return /\.(md|markdown|mdx)$/i.test(path);
}

/** The file name of a path with `/` or `\` separators. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** The kind of a file, for its tab icon (#1466). Told by the extension: the content is not read. */
export type PreviewKind = "markdown" | "text" | "image" | "data" | "other";

const KIND_PATTERNS: [PreviewKind, RegExp][] = [
  ["markdown", /\.(md|markdown|mdx)$/i],
  ["image", /\.(png|jpe?g|gif|webp|bmp|ico|svg)$/i],
  ["data", /\.(csv|tsv|json|ya?ml|toml|xml)$/i],
  [
    "text",
    /\.(txt|log|ini|conf|cfg|env|rs|ts|tsx|js|jsx|mjs|cjs|py|go|java|kt|c|h|cc|cpp|hpp|cs|rb|php|sh|ps1|sql|css|scss|html|htm|svelte|vue|swift|lua)$/i,
  ],
];

/** The kind of the file at `path`; `other` for an unknown extension and for no extension. */
export function previewKind(path: string): PreviewKind {
  return KIND_PATTERNS.find(([, pattern]) => pattern.test(path))?.[0] ?? "other";
}

/**
 * The tab titles of the open preview files (#1466): the file name, and where two of the files share
 * one, the fewest parent directories that tell them apart (`a/notes.md`, `b/notes.md`). Keyed by path.
 */
export function previewTitles(paths: readonly string[]): Map<string, string> {
  const segments = (path: string) => path.split(/[\\/]/).filter(Boolean);
  const tail = (path: string, depth: number) => segments(path).slice(-depth).join("/");
  const titles = new Map<string, string>();
  for (const path of paths) {
    const name = fileName(path);
    const same = paths.filter((other) => other !== path && fileName(other) === name);
    let depth = 1;
    if (same.length > 0) {
      depth = 2;
      while (
        depth < segments(path).length &&
        same.some((other) => tail(other, depth) === tail(path, depth))
      ) {
        depth++;
      }
    }
    titles.set(path, tail(path, depth));
  }
  return titles;
}

/** `1536` as `1.5 KiB`. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
}

/** The bytes of a base64 string. */
export function decodeBase64(data: string): Uint8Array<ArrayBuffer> {
  const binary = atob(data);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

export const MIN_SCALE = 0.05;
export const MAX_SCALE = 32;

/**
 * The scale of an image after one wheel step: up zooms in, down zooms out, one notch (100 px)
 * by about 22 %. `deltaMode` is that of the event (lines count as 16 px, pages as one notch).
 */
export function wheelScale(scale: number, deltaY: number, deltaMode = 0): number {
  const pixels = deltaY * (deltaMode === 1 ? 16 : deltaMode === 2 ? 100 : 1);
  const step = Math.max(-100, Math.min(100, pixels));
  return Math.max(MIN_SCALE, Math.min(MAX_SCALE, scale * Math.exp(-step * 0.002)));
}

/** The notice for a file that is not shown, `null` for a text file or an image. */
export function previewNotice(data: FilePreviewData): string | null {
  switch (data.state) {
    case "binary":
      return `Binary file (${formatSize(data.size)}): there is no preview. Open it in the editor.`;
    case "too_large":
      return `Too large to preview (${formatSize(data.size)}, the limit is ${data.limit / (1024 * 1024)} MiB). Open it in the editor.`;
    default:
      return null;
  }
}

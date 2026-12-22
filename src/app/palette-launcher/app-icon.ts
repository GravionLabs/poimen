/** The app icon (`src-tauri/icons/source/icon.svg`, kept equal by the spec) as an image address. */
export const APP_ICON_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024"><defs><linearGradient id="bg" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#F6DFA6"/><stop offset="1" stop-color="#E9A93F"/></linearGradient></defs><rect x="100" y="100" width="824" height="824" rx="185" ry="185" fill="url(#bg)"/><g transform="translate(100 100) scale(1.609375)"><path d="M 120 232 C 120 186 150 166 196 166 H 396 M 208 166 V 392 M 320 166 V 340 C 320 380 344 396 384 386" fill="none" stroke="#0F2A2B" stroke-width="54" stroke-linecap="round" stroke-linejoin="round"/></g></svg>';

export const APP_ICON = `data:image/svg+xml,${encodeURIComponent(APP_ICON_SVG)}`;

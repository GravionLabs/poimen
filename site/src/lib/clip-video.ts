// Starts the videos of `clipVideoHtml` (`videos.mts`): `autoplay` cannot follow
// `prefers-reduced-motion`, so the video starts here; with reduced motion it keeps its poster and
// gets controls to start it by hand. In the light theme it takes its light poster.
const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
const light = document.documentElement.dataset["theme"] === "light";
for (const video of document.querySelectorAll<HTMLVideoElement>("video.clip-video")) {
  const lightPoster = video.dataset["posterLight"];
  if (light && lightPoster) video.poster = lightPoster;
  if (reduced) {
    video.controls = true;
  } else {
    video.autoplay = true;
    void video.play().catch(() => {});
  }
}

import { errorText } from "./api";

export interface Clip { name: string; frames: string[]; seconds: number }
const FRAMES = 8, SIDE = 448;

/** Pictures spread evenly over a video, read in the window itself. The file goes nowhere. */
export async function readVideo(file: File): Promise<Clip> {
  const url = URL.createObjectURL(file);
  const v = document.createElement("video");
  v.muted = true;
  v.preload = "auto";
  const wait = (event: string, start: () => void) => new Promise<void>((ok, no) => {
    const end = (f: () => void) => () => { clearTimeout(t); v.removeEventListener(event, good); v.removeEventListener("error", bad); f(); };
    const good = end(ok), bad = end(() => no(new Error("This video cannot be opened. MP4 (H.264) and WebM work.")));
    const t = setTimeout(end(() => no(new Error("The video took too long to open."))), 15000);
    v.addEventListener(event, good);
    v.addEventListener("error", bad);
    start();
  });
  try {
    await wait("loadeddata", () => { v.src = url; });
    // Recordings made in a browser carry no length until they have been read to the end.
    if (!Number.isFinite(v.duration)) await wait("seeked", () => { v.currentTime = 1e7; });
    const seconds = Number.isFinite(v.duration) ? v.duration : v.currentTime;
    if (!v.videoWidth || !(seconds > 0)) throw new Error("This file has no picture to look at.");
    const k = Math.min(1, SIDE / Math.max(v.videoWidth, v.videoHeight));
    const c = document.createElement("canvas");
    [c.width, c.height] = [Math.max(1, Math.round(v.videoWidth * k)), Math.max(1, Math.round(v.videoHeight * k))];
    const g = c.getContext("2d")!;
    const frames: string[] = [];
    for (let i = 0; i < FRAMES; i++) {
      await wait("seeked", () => { v.currentTime = (seconds * (i + 0.5)) / FRAMES; });
      g.drawImage(v, 0, 0, c.width, c.height);
      frames.push(c.toDataURL("image/jpeg", 0.8).split(",")[1]!);
    }
    return { name: file.name, frames, seconds };
  } catch (e) {
    throw new Error(errorText(e));
  } finally {
    v.removeAttribute("src");
    v.load();
    URL.revokeObjectURL(url);
  }
}
const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
/** Tells the model, and the reader, what the pictures are. */
export const clipNote = (c: Clip) => `[Video ${c.name}, ${clock(c.seconds)} long: ${c.frames.length} pictures in order]`;

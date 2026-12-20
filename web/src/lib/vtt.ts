/**
 * Minimal WebVTT parser. Bopfin renders subtitle cues itself (instead of native
 * `<track>` elements) so cues stay in sync when an HLS transcode session starts
 * mid-file and the media timeline no longer begins at zero.
 */

export interface Cue {
  start: number;
  end: number;
  text: string;
}

const TIMING = /((?:\d+:)?\d{1,2}:\d{2}[.,]\d{1,3})\s+-->\s+((?:\d+:)?\d{1,2}:\d{2}[.,]\d{1,3})/;

function parseTime(stamp: string): number {
  const [clock = "0", fraction = "0"] = stamp.replace(",", ".").split(".");
  const seconds = clock
    .split(":")
    .map(Number)
    .reduce((total, part) => total * 60 + part, 0);
  return seconds + Number(`0.${fraction}`);
}

const ENTITIES: Record<string, string> = {
  "&amp;": "&",
  "&lt;": "<",
  "&gt;": ">",
  "&nbsp;": " ",
  "&quot;": '"',
  "&#39;": "'",
  "&lrm;": "",
  "&rlm;": "",
};

function cleanText(text: string): string {
  return text
    .replace(/\{\\[^}]*\}/g, "") // ASS override blocks that survive SRT conversion
    .replace(/<[^>]+>/g, "")
    .replace(/&(?:amp|lt|gt|nbsp|quot|#39|lrm|rlm);/g, (entity) => ENTITIES[entity] ?? entity)
    .trim();
}

export function parseVtt(source: string): Cue[] {
  const cues: Cue[] = [];
  const blocks = source.replace(/\r\n?/g, "\n").replace(/^\uFEFF/, "").split(/\n{2,}/);
  for (const block of blocks) {
    const lines = block.split("\n");
    const timingIndex = lines.findIndex((line) => TIMING.test(line));
    if (timingIndex === -1) continue;
    const match = TIMING.exec(lines[timingIndex]);
    if (!match) continue;
    const text = cleanText(lines.slice(timingIndex + 1).join("\n"));
    if (!text) continue;
    cues.push({ start: parseTime(match[1]), end: parseTime(match[2]), text });
  }
  return cues.sort((a, b) => a.start - b.start);
}

/** Text of every cue active at `time`, top to bottom. */
export function activeCueText(cues: Cue[], time: number): string {
  let text = "";
  for (const cue of cues) {
    if (cue.start > time) break;
    if (cue.end >= time) text = text ? `${text}\n${cue.text}` : cue.text;
  }
  return text;
}

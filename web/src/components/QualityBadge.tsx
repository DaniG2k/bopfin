import type { Track } from "../api/types";
import { audioBadge } from "../lib/format";
import { Pill } from "./ui";

/** `FLAC 96kHz` / `MP3 320k` pill, tinted by fidelity. */
export function QualityBadge({ track }: { track: Track }) {
  const badge = audioBadge(track);
  return (
    <Pill tone={badge.tone} title={badge.title}>
      {badge.label}
    </Pill>
  );
}

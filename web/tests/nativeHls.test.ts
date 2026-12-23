import { afterEach, describe, expect, spyOn, test } from "bun:test";
import { fetchHlsPlaylist } from "../src/api/client";
import { decideEnd, needsKeepAlive, parseHlsPlaylist, progressCompleted, type PlaylistCheck } from "../src/lib/nativeHls";

const HEADER = "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:4\n#EXT-X-PLAYLIST-TYPE:EVENT\n";
const segments = (count: number) => Array.from({ length: count }, (_, i) => `#EXTINF:4.000000,\nseg_${i}.ts\n`).join("");
const growing = parseHlsPlaylist(HEADER + segments(25));
const finished = parseHlsPlaylist(`${HEADER}${segments(25)}#EXT-X-ENDLIST\n`);

const ok = (playlist = finished, confirmedComplete = false): PlaylistCheck => ({ status: "ok", playlist, confirmedComplete });
const failed: PlaylistCheck = { status: "transcode_failed" };
const unavailable: PlaylistCheck = { status: "unavailable" };

const end = { check: ok(), reached: 100, offset: 0, runtime: 100, restartPending: false };

describe("parseHlsPlaylist", () => {
  test("adds up the segments and tells a growing playlist from a finished one", () => {
    expect(growing).toEqual({ duration: 100, finished: false });
    expect(finished).toEqual({ duration: 100, finished: true });
    expect(parseHlsPlaylist("#EXTM3U\r\n#EXTINF:3.5,\r\na.ts\r\n#EXT-X-ENDLIST\r\n")).toEqual({ duration: 3.5, finished: true });
    expect(parseHlsPlaylist("")).toEqual({ duration: 0, finished: false });
  });

  test("only takes the tag itself for the end", () => {
    expect(parseHlsPlaylist("#EXTM3U\n# not #EXT-X-ENDLIST yet\n").finished).toBe(false);
  });
});

describe("progressCompleted", () => {
  test("keeps unconfirmed native HLS progress from auto-completing at 93%", () => {
    expect(progressCompleted(false, true)).toBe(false);
    expect(progressCompleted(true, true)).toBe(true);
    expect(progressCompleted(false, false)).toBeNull();
    expect(progressCompleted(true, false)).toBe(true);
  });
});

describe("decideEnd", () => {
  test("a growing playlist is never the end", () => {
    expect(decideEnd({ ...end, check: ok(growing), runtime: 7200 })).toBe("recover");
    expect(decideEnd({ ...end, check: ok(growing), runtime: 0 })).toBe("recover");
    expect(decideEnd({ ...end, check: ok(growing) })).toBe("recover");
  });

  test("a confirmed transcoder failure always recovers even near the scanned runtime", () => {
    expect(decideEnd({ ...end, check: failed, reached: 98, runtime: 100 })).toBe("recover");
    expect(decideEnd({ ...end, check: failed, reached: 100, runtime: 100 })).toBe("recover");
  });

  test("a finished playlist is the end once played", () => {
    expect(decideEnd(end)).toBe("complete");
    expect(decideEnd({ ...end, reached: 95 })).toBe("complete");
    expect(decideEnd({ ...end, runtime: 0 })).toBe("complete");
    expect(decideEnd({ ...end, reached: 60 })).toBe("recover");
  });

  test("a server-confirmed clean finish completes even when scanned runtime metadata is long", () => {
    const shortFinished = { duration: 587, finished: true };
    expect(decideEnd({ ...end, check: ok(shortFinished, true), reached: 587, runtime: 600 })).toBe("complete");
    // Without server confirmation, inaccurate runtime still triggers recovery.
    expect(decideEnd({ ...end, check: ok(shortFinished, false), reached: 587, runtime: 600 })).toBe("recover");
    // Even with server confirmation, stopping well before the playlist end still recovers.
    expect(decideEnd({ ...end, check: ok(shortFinished, true), reached: 400, runtime: 600 })).toBe("recover");
  });

  test("an unconfirmed finished playlist has to cover the scanned runtime", () => {
    expect(decideEnd({ ...end, runtime: 7200 })).toBe("recover");
    // Two percent of a film may well be missing.
    expect(decideEnd({ ...end, check: ok({ duration: 7080, finished: true }), reached: 7080, runtime: 7200 })).toBe("complete");
  });

  test("without a playlist the scanned runtime decides", () => {
    expect(decideEnd({ ...end, check: unavailable })).toBe("complete");
    expect(decideEnd({ ...end, check: unavailable, reached: 60 })).toBe("recover");
    expect(decideEnd({ ...end, check: unavailable, runtime: 0 })).toBe("recover");
  });

  test("streams that begin in the middle of a title", () => {
    const late = { ...end, offset: 3500, runtime: 3600 };
    expect(decideEnd(late)).toBe("complete");
    expect(decideEnd({ ...late, check: unavailable })).toBe("complete");
    expect(decideEnd({ ...late, check: ok(growing) })).toBe("recover");
    expect(decideEnd({ ...late, check: failed })).toBe("recover");
    expect(decideEnd({ ...late, offset: 1000 })).toBe("recover");
    expect(decideEnd({ ...late, offset: 1000, check: unavailable })).toBe("recover");
  });

  test("nothing ends while a restart is pending", () => {
    for (const check of [ok(finished, true), ok(growing), failed, unavailable]) {
      expect(decideEnd({ ...end, check, restartPending: true })).toBe("ignore");
    }
  });
});

describe("fetchHlsPlaylist", () => {
  const fetchSpy = spyOn(globalThis, "fetch");
  afterEach(() => {
    fetchSpy.mockReset();
  });

  test("loads, parses, and reads server completion header", async () => {
    fetchSpy.mockResolvedValue(
      new Response(`${segments(2)}#EXT-X-ENDLIST\n`, { headers: { "x-bopfin-hls-complete": "true" } }),
    );
    expect(await fetchHlsPlaylist("/index.m3u8")).toEqual({
      status: "ok",
      playlist: { duration: 8, finished: true },
      confirmedComplete: true,
    });
  });

  test("distinguishes 502 transcode_failed from 404 unavailable", async () => {
    fetchSpy.mockResolvedValue(
      new Response(JSON.stringify({ error: { code: "transcode_failed", message: "boom" } }), { status: 502 }),
    );
    expect(await fetchHlsPlaylist("/index.m3u8")).toEqual({ status: "transcode_failed" });

    fetchSpy.mockResolvedValue(new Response("{}", { status: 404 }));
    const check = await fetchHlsPlaylist("/index.m3u8");
    expect(check).toEqual({ status: "unavailable" });
    expect(decideEnd({ ...end, check, runtime: 7200 })).toBe("recover");
  });
});

test("the server is only told about streams that are still wanted", () => {
  const state = { paused: false, over: false, bufferedAhead: 10 };
  expect(needsKeepAlive(state)).toBe(false);
  expect(needsKeepAlive({ ...state, paused: true })).toBe(true);
  expect(needsKeepAlive({ ...state, bufferedAhead: 120 })).toBe(true);
  expect(needsKeepAlive({ paused: true, over: true, bufferedAhead: 120 })).toBe(false);
});

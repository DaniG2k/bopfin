import { describe, expect, spyOn, test } from "bun:test";
import { api, audioStreamUrl } from "../src/api/client";
import type { Track } from "../src/api/types";
import { AudioEngine, deckSummary } from "../src/lib/audioEngine";

function song(id: string): Track {
  return { id, title: id, duration_sec: 60 } as Track;
}

/** Only the media element needs a browser. Keep the real engine and state transitions. */
function player(ids: string[], index = 0) {
  const audio = {
    src: "",
    loads: 0,
    paused: true,
    addEventListener() {},
    load() { this.loads++; },
    pause() { this.paused = true; },
    play() { this.paused = false; return Promise.resolve(); },
    removeAttribute(name: string) { if (name === "src") this.src = ""; },
  };
  const original = Object.getOwnPropertyDescriptor(globalThis, "document");
  Object.defineProperty(globalThis, "document", { configurable: true, value: { createElement: () => audio } });
  try {
    const engine = new AudioEngine();
    engine.playTracks(ids.map(song), index);
    return { engine, audio };
  } finally {
    if (original) Object.defineProperty(globalThis, "document", original);
    else Reflect.deleteProperty(globalThis, "document");
  }
}

describe("AudioEngine.removeTrack", () => {
  test("drops copies before and after the current entry without reloading it", () => {
    const { engine, audio } = player(["a", "b", "c", "a"], 1);
    const current = engine.current?.key;
    engine.addToQueue([song("a")]);
    engine.removeTrack("a");
    expect(engine.getState().queue.map((entry) => entry.track.id)).toEqual(["b", "c"]);
    expect(engine.current?.key).toBe(current);
    expect(engine.getState().index).toBe(0);
    expect(deckSummary(engine.getState())).toMatchObject({ position: 1, total: 2 });
    engine.removeTrack("c");
    expect(engine.current?.key).toBe(current);
    expect(audio.loads).toBe(1);
  });

  for (const paused of [false, true]) {
    test(`loads the next distinct song and stays ${paused ? "paused" : "playing"}`, () => {
      const { engine, audio } = player(["a", "b", "a", "a", "c"], 2);
      if (paused) engine.pause();
      engine.removeTrack("a");
      expect(engine.current?.track.id).toBe("c");
      expect(engine.getState().index).toBe(1);
      expect(engine.getState().playing).toBe(!paused);
      expect(audio.paused).toBe(paused);
      expect(audio.src).toBe(audioStreamUrl("c", "original"));
      expect(audio.loads).toBe(2);
    });
  }

  test("releases the last song and closes the queue", () => {
    const { engine, audio } = player(["a"]);
    engine.setQueueOpen(true);
    engine.removeTrack("a");
    expect(engine.getState()).toMatchObject({ queue: [], index: -1, source: null, playing: false, queueOpen: false });
    expect(audio.src).toBe("");
    expect(audio.paused).toBe(true);
  });

  test("does not replay history after removing the final upcoming song", async () => {
    const { engine, audio } = player(["a", "b"], 1);
    await engine.removeTrack("b");
    expect(engine.current).toBeNull();
    expect(audio.paused).toBe(true);
  });

  test("shifts query offsets and ignores a stale prefetch at a page boundary", async () => {
    const { engine } = player([]);
    const pages = spyOn(api, "tracks")
      .mockResolvedValueOnce({ items: [song("a")], total: 2 })
      .mockResolvedValueOnce({ items: [song("b")], total: 1 });
    try {
      engine.playQuery({ label: "Tracks", tracks: [song("a")], baseOffset: 0, index: 0, total: 2, query: {} });
      await engine.removeTrack("a");
      expect(pages.mock.calls.map(([q]) => q.offset)).toEqual([1, 0]);
      expect(engine.getState().queue.map((entry) => entry.track.id)).toEqual(["b"]);
      expect(engine.current?.track.id).toBe("b");
      expect(engine.getState().playing).toBe(true);
    } finally {
      pages.mockRestore();
    }
  });

  test("keeps shuffle positions and the server cursor stable", async () => {
    const { engine } = player([]);
    const deal = spyOn(api, "shuffle").mockResolvedValue({
      session_id: "deck", seed: 10, mode: "smart", total_tracks: 3, offset: 0,
      next_offset: 3, exhausted: true, tracks: ["a", "b", "c"].map(song),
    });
    try {
      await engine.startShuffle();
      engine.removeTrack("a");
      expect(engine.current?.track.id).toBe("b");
      expect(engine.getState().source).toMatchObject({ nextOffset: 3, total: 3 });
      expect(deckSummary(engine.getState())).toMatchObject({ position: 2, total: 3 });
    } finally {
      deal.mockRestore();
    }
  });
});

import { describe, expect, test } from "bun:test";
import {
  DEFAULT_MUSIC_LIMIT,
  LARGE_ALL_THRESHOLD,
  isLargeAllView,
  musicLimitNumber,
  pageBounds,
  parseMusicLimit,
  rangeSummary,
  storableMusicLimit,
} from "../src/lib/musicPage";

describe("musicPage helpers", () => {
  test("parses valid limits and falls back to 200", () => {
    expect(DEFAULT_MUSIC_LIMIT).toBe("200");
    expect(parseMusicLimit("200")).toBe("200");
    expect(parseMusicLimit("500")).toBe("500");
    expect(parseMusicLimit("all")).toBe("all");
    expect(parseMusicLimit("100")).toBe("200");
    expect(parseMusicLimit(null)).toBe("200");
    expect(parseMusicLimit(undefined)).toBe("200");
  });

  test("maps limits to numeric sizes and avoids persisting 'all'", () => {
    expect(musicLimitNumber("200")).toBe(200);
    expect(musicLimitNumber("500")).toBe(500);
    expect(musicLimitNumber("all")).toBeNull();
    expect(storableMusicLimit("200")).toBe("200");
    expect(storableMusicLimit("500")).toBe("500");
    expect(storableMusicLimit("all")).toBeNull();
  });

  test("computes bounded page windows and clamps out-of-range pages", () => {
    expect(pageBounds(0, "200", 0)).toEqual({ page: 0, totalPages: 1, offset: 0, count: 0, start: 0, end: 0 });
    expect(pageBounds(450, "200", 0)).toEqual({ page: 0, totalPages: 3, offset: 0, count: 200, start: 1, end: 200 });
    expect(pageBounds(450, "200", 2)).toEqual({ page: 2, totalPages: 3, offset: 400, count: 50, start: 401, end: 450 });
    expect(pageBounds(450, "200", 99)).toEqual({ page: 2, totalPages: 3, offset: 400, count: 50, start: 401, end: 450 });
    expect(pageBounds(450, "200", -4)).toEqual({ page: 0, totalPages: 3, offset: 0, count: 200, start: 1, end: 200 });
    expect(pageBounds(1200, "500", 1)).toEqual({ page: 1, totalPages: 3, offset: 500, count: 500, start: 501, end: 1000 });
  });

  test("handles 'all' mode as a single full-library page", () => {
    expect(pageBounds(18432, "all", 5)).toEqual({
      page: 0,
      totalPages: 1,
      offset: 0,
      count: 18432,
      start: 1,
      end: 18432,
    });
  });

  test("flags large 'all' views for performance notices", () => {
    expect(isLargeAllView(LARGE_ALL_THRESHOLD - 1, "all")).toBe(false);
    expect(isLargeAllView(LARGE_ALL_THRESHOLD, "all")).toBe(true);
    expect(isLargeAllView(25000, "200")).toBe(false);
    expect(isLargeAllView(25000, "500")).toBe(false);
  });

  test("rejects stored values of the wrong type", () => {
    for (const raw of [200, 500, "", "ALL", {}, ["200"]]) expect(parseMusicLimit(raw)).toBe("200");
  });

  test("adds a page only once the previous one is full", () => {
    expect(pageBounds(200, "200", 0)).toMatchObject({ totalPages: 1, count: 200, end: 200 });
    expect(pageBounds(201, "200", 1)).toEqual({ page: 1, totalPages: 2, offset: 200, count: 1, start: 201, end: 201 });
    expect(pageBounds(1000, "500", 1)).toMatchObject({ totalPages: 2, count: 500, end: 1000 });
  });

  test("falls back to the last page when a scan shrinks the library", () => {
    expect(pageBounds(18432, "200", 92)).toMatchObject({ page: 92, start: 18401, end: 18432 });
    expect(pageBounds(250, "200", 92)).toMatchObject({ page: 1, start: 201, end: 250 });
    expect(pageBounds(0, "200", 92)).toMatchObject({ page: 0, count: 0, start: 0, end: 0 });
  });

  test("pages cover every item exactly once", () => {
    for (const limit of ["200", "500"] as const) {
      for (const total of [1, 199, 200, 201, 999, 1000, 1001]) {
        const { totalPages } = pageBounds(total, limit, 0);
        let next = 0;
        for (let page = 0; page < totalPages; page++) {
          const bounds = pageBounds(total, limit, page);
          expect(bounds.offset).toBe(next);
          next += bounds.count;
        }
        expect(next).toBe(total);
      }
    }
  });

  test("summarises a range only when there is more than one page", () => {
    // Digit grouping follows the reader's locale.
    const n = (value: number) => new Intl.NumberFormat().format(value);
    expect(rangeSummary(0, "200", 0, "track")).toBe("0 tracks");
    expect(rangeSummary(1, "200", 0, "album")).toBe("1 album");
    expect(rangeSummary(200, "200", 0, "track")).toBe("200 tracks");
    expect(rangeSummary(450, "200", 1, "track")).toBe("201–400 of 450 tracks");
    expect(rangeSummary(450, "200", 99, "track")).toBe("401–450 of 450 tracks");
    expect(rangeSummary(18432, "all", 0, "track")).toBe(`${n(18432)} tracks`);
  });
});

import { expect, test } from "bun:test";
import { RecoveryBudget } from "../src/lib/recovery";

const MINUTE = 60_000;

/** Reports playback the way `timeupdate` does. */
function play(budget: RecoveryBudget, from: number, seconds: number) {
  for (let time = from; time <= from + seconds; time += 0.25) budget.progress(time);
}

test("restarts take longer each time and then stop", () => {
  const budget = new RecoveryBudget();
  expect([0, 1, 2, 3, 4].map((now) => budget.next(now))).toEqual([0, 1000, 3000, null, null]);
});

test("failing again after some seconds is still failing", () => {
  const budget = new RecoveryBudget();
  const delays = [0, 1, 2, 3].map((i) => {
    play(budget, 0, 11);
    return budget.next(i * 15_000);
  });
  expect(delays).toEqual([0, 1000, 3000, null]);
});

test("sustained playback earns new restarts", () => {
  const budget = new RecoveryBudget();
  for (const now of [0, 1, 2]) budget.next(now);
  play(budget, 500, 31);
  expect(budget.next(MINUTE)).toBe(0);
});

test("seeking is not playing", () => {
  const budget = new RecoveryBudget();
  for (const now of [0, 1, 2]) budget.next(now);
  for (const time of [0, 600, 1200, 60, 5000]) budget.progress(time);
  // Small jumps, announced by the element.
  for (let time = 0; time < 100; time += 4) {
    budget.interrupt();
    budget.progress(time);
  }
  expect(budget.next(MINUTE)).toBeNull();
});

test("a stream that keeps breaking is given up on, however well it plays in between", () => {
  const budget = new RecoveryBudget();
  const delays = Array.from({ length: 7 }, (_, i) => {
    play(budget, 0, 40);
    return budget.next(i * MINUTE);
  });
  expect(delays).toEqual([0, 0, 0, 0, 0, 0, null]);
  // The first ones are forgotten after a while.
  expect(budget.next(11 * MINUTE)).not.toBeNull();
});

test("the viewer can always ask again", () => {
  const budget = new RecoveryBudget();
  for (const now of [0, 1, 2, 3]) budget.next(now);
  budget.reset();
  expect(budget.next(4)).toBe(0);
});

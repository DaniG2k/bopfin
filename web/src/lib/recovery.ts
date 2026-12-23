/** Wait before each restart in a row. The first is immediate: most often it is all it takes. */
const DELAYS_MS = [0, 1000, 3000];
/** Playing for this long shows that a restart has worked. */
const SUSTAINED_SEC = 30;
/** However well playback goes in between, a stream that breaks this often is given up on. */
const MAX_IN_WINDOW = 6;
const WINDOW_MS = 10 * 60_000;
/** The clock moves by less than this between two reports, even at double speed. */
const MAX_STEP_SEC = 5;

/** Decides how often a broken stream may be restarted before the viewer has to be told. */
export class RecoveryBudget {
  private inARow = 0;
  private recent: number[] = [];
  private played = 0;
  private lastTime: number | null = null;

  /** Milliseconds to wait before restarting the stream, or `null` to give up. */
  next(now: number): number | null {
    this.recent = this.recent.filter((time) => now - time < WINDOW_MS);
    if (this.inARow >= DELAYS_MS.length || this.recent.length >= MAX_IN_WINDOW) return null;
    this.recent.push(now);
    this.played = 0;
    this.interrupt();
    return DELAYS_MS[this.inARow++];
  }

  /** Reports the media time during playback. Only time that was really played counts, not seeking. */
  progress(mediaTime: number): void {
    const step = this.lastTime === null ? 0 : mediaTime - this.lastTime;
    this.lastTime = mediaTime;
    if (step <= 0 || step > MAX_STEP_SEC) return;
    this.played += step;
    if (this.played >= SUSTAINED_SEC) this.inARow = 0;
  }

  /** The media time is about to jump. */
  interrupt(): void {
    this.lastTime = null;
  }

  /** The viewer asked for a stream: whatever happened before no longer matters. */
  reset(): void {
    this.inARow = 0;
    this.recent = [];
    this.played = 0;
    this.interrupt();
  }
}

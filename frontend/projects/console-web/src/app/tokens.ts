/**
 * How full a conversation's context is, in the words a glance wants. Shared by
 * the list and the session, so `496k / 1M` and `496,231` do not read as two
 * measurements.
 */

/** Tokens, at the precision a glance wants: `496k`, `1M`. */
export function tokens(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(count % 1_000_000 === 0 ? 0 : 1)}M`;
  return `${Math.round(count / 1000)}k`;
}

/** How full a context is, for the bar that says so. */
export interface Filled {
  /** Percent of the window in use. */
  readonly fill?: number;
  /** How near compaction: towards amber, then towards red, each 0–1. */
  readonly warm?: number;
  readonly hot?: number;
}

/**
 * How full, and how near compaction. Towards amber from 80% to 90%, squared, so
 * it stays quiet early; towards red from 90% to 95%, linear, since past 95% a
 * compaction has no room left to write its summary. Nothing where either half
 * is unknown.
 */
export function filled(context?: number, window?: number): Filled {
  if (!context || !window) return {};
  const fill = Math.round((context / window) * 100);
  const ramp = (from: number, to: number) => Math.min(1, Math.max(0, (fill - from) / (to - from)));
  return { fill, warm: ramp(80, 90) ** 2, hot: ramp(90, 95) };
}

/**
 * How full the context is, as `496k / 1M`, when there is anything to say. The
 * window is declared on the result line only, so a conversation that is not
 * running knows how full it is and not what it is full of; the count alone
 * beats nothing.
 */
export function fullness(context?: number, window?: number): string | undefined {
  if (!context) return undefined;
  return window ? `${tokens(context)} / ${tokens(window)}` : tokens(context);
}

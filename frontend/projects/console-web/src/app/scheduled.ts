import { clock } from './clock';
import type { Scheduled } from './generated/Scheduled';

/** The id a `/loop`'s next turn goes by: `protocol::WAKEUP` in the runner. */
const WAKEUP = 'wakeup';

/**
 * When a prompt set for later reaches its session, in a few words: its time,
 * where the runner knows it, else its schedule as the CLI worded it.
 */
export function when(job: Scheduled, now: Date = new Date()): string {
  if (job.at !== undefined) return `${job.id === WAKEUP ? 'wakes' : 'once'} ${clock(job.at, now)}`;
  return `${job.recurring ? 'repeats' : 'once'} ${job.schedule ?? ''}`.trim();
}

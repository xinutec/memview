import { clock } from './clock';
import type { Scheduled } from './generated/Scheduled';

/** A cron line with its minute, hour, day and month all given: one moment a year. */
const PINNED = /^(\d{1,2}) (\d{1,2}) (\d{1,2}) (\d{1,2}) \*$/;

/**
 * When a prompt set for later reaches its session, in a few words. A wakeup has
 * a time. A job has its schedule as the CLI worded it, read as a moment where
 * it names one — a one-shot is made as `3 4 7 8 *`, which nobody reads at a glance.
 */
export function when(job: Scheduled, now: Date = new Date()): string {
  if (job.at !== undefined) return `wakes ${clock(job.at, now)}`;
  const schedule = job.schedule ?? '';
  const pinned = PINNED.exec(schedule);
  if (!job.recurring && pinned) {
    const [minute, hour, day, month] = pinned.slice(1).map(Number);
    // The year it next comes round in, the CLI's clock being this reader's.
    const moment = new Date(now.getFullYear(), (month ?? 1) - 1, day, hour, minute);
    if (moment.getTime() < now.getTime() - DAY_MS) moment.setFullYear(now.getFullYear() + 1);
    return `once ${clock(moment.getTime(), now)}`;
  }
  return job.recurring ? `repeats ${schedule}` : `once ${schedule}`;
}

/** A moment just gone is this year's, not next year's: it may be firing now. */
const DAY_MS = 86_400_000;

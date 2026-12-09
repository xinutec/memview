import { describe, expect, it } from 'vitest';

import { when } from './scheduled';

describe('when a prompt set for later comes', () => {
  // Midday, local time, so the times of day read the same in any timezone.
  const NOW = new Date(2026, 11, 9, 12, 0);

  it('gives a wakeup its time of day', () => {
    const at = new Date(2026, 11, 9, 14, 44).getTime();
    expect(when({ id: 'wakeup', recurring: false, at }, NOW)).toMatch(/^wakes 0?2:44|^wakes 14:44/);
  });

  it('reads a one-shot made as a cron line as the moment it names', () => {
    const later = when({ id: 'a', recurring: false, schedule: '3 16 9 12 *' }, NOW);
    expect(later).toMatch(/^once (0?4:03|16:03)/);
    // Another day says which day.
    const august = when({ id: 'a', recurring: false, schedule: '3 4 7 8 *' }, NOW);
    expect(august).toMatch(/^once .*Aug.*(0?4:03)/);
  });

  it('keeps a moment just gone in this year', () => {
    // It may be firing now; next year's date would read as eleven months off.
    const said = when({ id: 'a', recurring: false, schedule: '55 11 9 12 *' }, NOW);
    expect(said).toMatch(/^once 11:55/);
  });

  it('says a recurring schedule as the CLI worded it', () => {
    expect(when({ id: 'b', recurring: true, schedule: 'every 5 minutes' }, NOW)).toBe(
      'repeats every 5 minutes',
    );
    // And a one-shot whose line names no single moment.
    expect(when({ id: 'c', recurring: false, schedule: '*/5 * * * *' }, NOW)).toBe(
      'once */5 * * * *',
    );
  });
});

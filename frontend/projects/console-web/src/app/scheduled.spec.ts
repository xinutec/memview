import { describe, expect, it } from 'vitest';

import { when } from './scheduled';

describe('when a prompt set for later comes', () => {
  // Midday, local time, so the times of day read the same in any timezone.
  const NOW = new Date(2026, 11, 9, 12, 0);

  it('gives a wakeup and a one-shot their time, with the day when it is not today', () => {
    const at = new Date(2026, 11, 9, 14, 44).getTime();
    expect(when({ id: 'wakeup', recurring: false, at }, NOW)).toMatch(/^wakes (0?2|14):44/);
    const august = new Date(2027, 7, 7, 4, 3).getTime();
    const once = when({ id: 'a', recurring: false, schedule: '3 4 7 8 *', at: august }, NOW);
    expect(once).toMatch(/^once .*Aug.*0?4:03/);
  });

  it('says a schedule as the CLI worded it, where no time is known', () => {
    expect(when({ id: 'b', recurring: true, schedule: '*/5 * * * *' }, NOW)).toBe(
      'repeats */5 * * * *',
    );
    expect(when({ id: 'c', recurring: false, schedule: 'every weekday' }, NOW)).toBe(
      'once every weekday',
    );
  });
});

import { DOCUMENT, Injectable, inject, signal } from '@angular/core';

/**
 * Pure black under a dark theme, chosen per device: on an OLED screen a black
 * pixel is off, and M3's dark surface is a near-black that keeps it lit. Off by
 * default, so the standard theme is what a new phone sees.
 *
 * A class on `html`, which `styles.scss` reads only under a dark scheme. Kept in
 * `localStorage` rather than [[Local]], because it is read before the first paint
 * by the inline script in `index.html` — an asynchronous store would show the
 * grey ground first and then swap.
 */
@Injectable({ providedIn: 'root' })
export class Black {
  /** Also written in `index.html`, which runs before any module. */
  static readonly KEY = 'console.black';
  static readonly CLASS = 'black';

  private readonly root = inject(DOCUMENT).documentElement;
  private readonly chosen = signal(this.root.classList.contains(Black.CLASS));

  /** Whether black is chosen. What the menu's check draws. */
  readonly on = this.chosen.asReadonly();

  toggle(): void {
    const on = !this.chosen();
    this.chosen.set(on);
    this.root.classList.toggle(Black.CLASS, on);
    // A WebView can have storage refused outright; the choice then lasts the visit.
    try {
      localStorage.setItem(Black.KEY, on ? 'yes' : 'no');
    } catch {
      // Nothing to report: the page already shows what was chosen.
    }
  }
}

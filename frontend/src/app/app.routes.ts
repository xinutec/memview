import { Routes } from '@angular/router';

import { IndexView } from './index-view';
import { Library } from './library';
import { ReaderView } from './reader-view';
import { TimelineView } from './timeline-view';

/**
 * Routes for the SPA — a real table (fleet convention). Every screen but the
 * front page is drilled into from it, the menu's included, so each declares up
 * (@xinutec/ui-scaffold; the user, 2026-09-27):
 *
 *   /              → everything that is known: the map of subjects
 *   /s/:subject    → everything known about one subject
 *   /by/:session   → what one session reads
 *   /search        → full-text search of the memories (?q=)
 *   /m/:name       → one memory: what it says, who reads it, what it connects to
 *   /index         → MEMORY.md, as a session is given it
 *   /doing         → what they did, minute by minute, opening onto the evidence
 *   /reader        → what the reader makes of the fleet's shell, and what it cannot
 *
 * The first five are one screen, which shows a list beside the map and a memory
 * beside its list where they fit, and is kept from one to the next (`same-screen.ts`).
 */
export const routes: Routes = [
  { path: '', component: Library },
  {
    path: 's/:subject',
    component: Library,
    data: { up: { path: '/', label: 'front page' } },
  },
  {
    path: 'by/:session',
    component: Library,
    data: { up: { path: '/', label: 'front page' } },
  },
  { path: 'search', component: Library, data: { up: { path: '/', label: 'front page' } } },
  {
    path: 'm/:name',
    component: Library,
    data: { up: { path: '/', label: 'back', opener: true } },
  },
  { path: 'index', component: IndexView, data: { up: { path: '/', label: 'front page' } } },
  // dev-lint: allow-unreached-route by its address: opening it takes the site down, as its data is larger than the server's memory
  { path: 'doing', component: TimelineView, data: { up: { path: '/', label: 'front page' } } },
  { path: 'reader', component: ReaderView, data: { up: { path: '/', label: 'front page' } } },
  { path: '**', redirectTo: '' },
];

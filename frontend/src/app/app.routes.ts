import { Routes } from '@angular/router';

import { AgentsView } from './agents-view';
import { IndexView } from './index-view';
import { Library } from './library';
import { ReaderView } from './reader-view';
import { SearchView } from './search-view';
import { TimelineView } from './timeline-view';

/**
 * Routes for the SPA — a real table (fleet convention). Every screen but the
 * front page is drilled into from it, the menu's included, so each declares up
 * (@xinutec/ui-scaffold; the user, 2026-09-27):
 *
 *   /              → everything that is known: the map of subjects
 *   /s/:subject    → everything known about one subject
 *   /m/:name       → one memory: what it says, who reads it, what it connects to
 *   /search        → full-text search of the memories (?q=)
 *   /index         → MEMORY.md, as a session is given it
 *   /agents        → which named session works where
 *   /doing         → what they did, minute by minute, opening onto the evidence
 *   /reader        → what the reader makes of the fleet's shell, and what it cannot
 *
 * The first three are one screen, which shows them side by side where they fit and
 * is kept from one to the next (`same-screen.ts`).
 */
export const routes: Routes = [
  { path: '', component: Library },
  {
    path: 's/:subject',
    component: Library,
    data: { up: { path: '/', label: 'front page' } },
  },
  {
    path: 'm/:name',
    component: Library,
    data: { up: { path: '/', label: 'back', opener: true } },
  },
  { path: 'search', component: SearchView, data: { up: { path: '/', label: 'front page' } } },
  { path: 'index', component: IndexView, data: { up: { path: '/', label: 'front page' } } },
  { path: 'agents', component: AgentsView, data: { up: { path: '/', label: 'front page' } } },
  { path: 'doing', component: TimelineView, data: { up: { path: '/', label: 'front page' } } },
  { path: 'reader', component: ReaderView, data: { up: { path: '/', label: 'front page' } } },
  { path: '**', redirectTo: '' },
];

import { HttpClient, HttpErrorResponse, HttpParams } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable } from 'rxjs';

import {
  CorpusRead,
  Evidence,
  Found,
  FrontPage,
  IndexPage,
  Me,
  MemoryPage,
  SessionPage,
  SubjectPage,
  Timeline,
  WorkMatch,
} from './models';

/** What to say where a page should have been. No answer says nothing about what is known. */
export function unanswered(error: Error | undefined): string {
  if (!error) return '';
  return error instanceof HttpErrorResponse && error.status === 404
    ? 'Nothing is known under this name.'
    : "This didn't load: the server didn't answer.";
}

/** Thin client over the memview backend. Same-origin in prod; via the dev
 *  proxy (proxy.conf.json) in `ng serve`. Session cookie rides along. */
@Injectable({ providedIn: 'root' })
export class MemviewApi {
  private http = inject(HttpClient);

  me(): Observable<Me> {
    return this.http.get<Me>('/api/me');
  }
  logout(): Observable<unknown> {
    return this.http.post('/logout', {});
  }

  index(): Observable<IndexPage> {
    return this.http.get<IndexPage>('/api/index');
  }

  overview(): Observable<FrontPage> {
    return this.http.get<FrontPage>('/api/overview');
  }

  subject(name: string): Observable<SubjectPage> {
    return this.http.get<SubjectPage>(`/api/subject/${encodeURIComponent(name)}`);
  }

  session(name: string): Observable<SessionPage> {
    return this.http.get<SessionPage>(`/api/session/${encodeURIComponent(name)}`);
  }

  memory(name: string): Observable<MemoryPage> {
    return this.http.get<MemoryPage>(`/api/memory/${encodeURIComponent(name)}`);
  }

  search(q: string): Observable<Found> {
    return this.http.get<Found>('/api/search', { params: { q } });
  }

  /** Who has been changing the files a query names. */
  work(q: string): Observable<WorkMatch[]> {
    return this.http.get<WorkMatch[]>('/api/work', { params: { q } });
  }

  /**
   * What the sessions did, newest first. Owner-only.
   *
   * Every filter is optional and they compose. A filter naming something the
   * corpus has never seen matches NOTHING rather than everything — the server
   * decides that, and the page must not "helpfully" drop an unmatched filter,
   * or "no such agent" would render as the whole history.
   */
  doing(filter: {
    agent?: string;
    project?: string;
    kind?: string;
    before?: number;
  }): Observable<Timeline> {
    let params = new HttpParams();
    for (const [key, value] of Object.entries(filter)) {
      if (value !== undefined && value !== '') params = params.set(key, String(value));
    }
    return this.http.get<Timeline>('/api/doing', { params });
  }

  /**
   * What one turn did, keyed by the `(agent, at)` its timeline row carries.
   *
   * A filter, not a join: the row already holds both halves of the key, so
   * opening it costs one request and no lookup table.
   */
  effects(agent: string, at: number): Observable<Evidence> {
    return this.http.get<Evidence>('/api/effects', {
      params: new HttpParams().set('agent', agent).set('at', String(at)),
    });
  }

  /**
   * What the reader makes of every shell command the fleet has run.
   *
   * One request, ~7 kB, and no parameters: the artefact is already the summary.
   * A 404 means nothing has been mined yet, which the view says out loud rather
   * than drawing as zeroes.
   */
  reading(): Observable<CorpusRead> {
    return this.http.get<CorpusRead>('/api/reading');
  }
}

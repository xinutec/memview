import { HttpClient, HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable } from 'rxjs';

import {
  Found,
  FrontPage,
  IndexPage,
  Me,
  MemoryPage,
  SessionPage,
  SubjectPage,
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
}

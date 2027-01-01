import { beforeEach, describe, expect, it } from 'vitest';
import { provideZonelessChangeDetection } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { provideRouter } from '@angular/router';

import { routes } from './app.routes';
import { Found, Hit, WorkMatch } from './models';
import { SearchView } from './search-view';

const hit = (name: string, passage: string | null = null): Hit => ({
  name,
  title: name,
  description: '',
  subject: 'river',
  mtype: 'project',
  reads: 3,
  created: null,
  passage,
});
const found = (hits: Hit[], extra: Partial<Found> = {}): Found => ({
  hits,
  found: hits.length,
  relaxed: false,
  ...extra,
});
const worker = (name: string, extra: Partial<WorkMatch> = {}): WorkMatch => ({
  name,
  edits: 35,
  reads: 1,
  matching: 1,
  files: [{ path: `${name}/main.rs`, edits: 35, reads: 1 }],
  ...extra,
});

describe('SearchView', () => {
  let fixture: ComponentFixture<SearchView>;
  let http: HttpTestingController;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [SearchView],
      providers: [
        provideZonelessChangeDetection(),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes),
      ],
    }).compileComponents();
    fixture = TestBed.createComponent(SearchView);
    http = TestBed.inject(HttpTestingController);
  });

  const memories = () => http.expectOne('/api/search?q=river%20boat');
  const work = () => http.expectOne('/api/work?q=river%20boat');
  const words = (el: Element | null) => el?.textContent.replace(/\s+/g, ' ').trim();

  async function search(answer: Found, workers: WorkMatch[] = []): Promise<HTMLElement> {
    fixture.componentRef.setInput('q', 'river boat');
    TestBed.tick();
    memories().flush(answer);
    work().flush(workers);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('lists what it found, each leading to a memory that keeps the results beside it', async () => {
    const el = await search(found([hit('project_river', 'the <b>river</b> rises')]));
    const row = el.querySelector('app-memory-row a');
    expect(row?.getAttribute('href')).toBe('/m/project_river?q=river%20boat');
    expect(el.querySelector('.passage b')?.textContent).toBe('river');
    expect(el.querySelector('.note')).toBeNull();
  });

  it('says when it answers another question than was asked, and when there is more', async () => {
    const el = await search(
      found([hit('project_river'), hit('project_boat')], { found: 340, relaxed: true }),
    );
    expect([...el.querySelectorAll('.note')].map(words)).toEqual([
      'Nothing has every word. These have some of them.',
      'These are the best 2 of 340.',
    ]);
  });

  it('names who works on it in a line, with the files behind it', async () => {
    const el = await search(found([]), [
      worker('boats', {
        reads: 4,
        matching: 12,
        files: [
          { path: 'boats/hull.rs', was: ['boats/keel.rs'], edits: 30, reads: 0 },
          { path: '/etc/boat.conf', host: 'odin', edits: 5, reads: 4 },
        ],
      }),
      ...['maps', 'hills', 'rain', 'wind'].map((name) => worker(name)),
    ]);
    expect(words(el.querySelector('summary'))).toBe(
      'Who works on this: boats, maps, hills and 2 more',
    );
    const first = el.querySelector('details section');
    expect(first?.querySelector('a')?.getAttribute('href')).toBe('/by/boats');
    expect(words(first?.querySelector('p') ?? null)).toBe(
      'Changed 35 and read 4 times, in 12 files.',
    );
    expect([...(first?.querySelectorAll('li') ?? [])].map(words)).toEqual([
      'boats/hull.rs was boats/keel.rs',
      'odin:/etc/boat.conf',
    ]);
  });

  it('says nothing of who works on it when nobody answered that', async () => {
    fixture.componentRef.setInput('q', 'river boat');
    TestBed.tick();
    memories().flush(found([hit('project_river')]));
    work().flush(null, { status: 500, statusText: 'Internal Server Error' });
    await fixture.whenStable();
    const el = fixture.nativeElement as HTMLElement;
    expect(el.querySelector('details')).toBeNull();
    expect(el.querySelectorAll('app-memory-row').length).toBe(1);
  });

  /** "No matches" is a claim about what is known, and a search that did not run has none. */
  it('tells a search that did not run from one that found nothing, and runs it again', async () => {
    fixture.componentRef.setInput('q', 'river boat');
    TestBed.tick();
    memories().flush(null, { status: 502, statusText: 'Bad Gateway' });
    work().flush([]);
    await fixture.whenStable();
    const el = fixture.nativeElement as HTMLElement;
    expect(el.textContent).toContain("didn't run");
    expect(el.textContent).not.toContain('No matches');
    el.querySelector<HTMLButtonElement>('button[type=button]')?.click();
    TestBed.tick();
    memories().flush(found([]));
    await fixture.whenStable();
    expect(el.textContent).not.toContain("didn't run");
    expect(el.textContent).toContain('No matches');
  });
});

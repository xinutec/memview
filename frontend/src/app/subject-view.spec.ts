import { beforeEach, describe, expect, it } from 'vitest';
import { provideZonelessChangeDetection } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { provideRouter } from '@angular/router';

import { Card, SubjectPage } from './models';
import { routes } from './app.routes';
import { SubjectView } from './subject-view';

const cards = (mtype: string, count: number): Card[] =>
  Array.from({ length: count }, (_, i) => ({
    name: `${mtype}_${i}`,
    title: `${mtype} ${i}`,
    description: '',
    subject: 'river',
    mtype,
    reads: count - i,
    created: null,
  }));

const page = (extra: Partial<SubjectPage>): SubjectPage => ({
  name: 'river',
  kind: 'project',
  about: 'The river.',
  memories: [],
  near: [],
  readers: [],
  ...extra,
});

describe('SubjectView', () => {
  let fixture: ComponentFixture<SubjectView>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [SubjectView],
      providers: [
        provideZonelessChangeDetection(),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes),
      ],
    }).compileComponents();
    fixture = TestBed.createComponent(SubjectView);
  });

  async function open(): Promise<HTMLElement> {
    fixture.componentRef.setInput('subject', 'with you');
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }
  const request = () => TestBed.inject(HttpTestingController).expectOne('/api/subject/with%20you');

  it('lists each type under its own heading, and the rest of a long one when asked', async () => {
    const el = await open();
    request().flush(page({ memories: [...cards('reference', 2), ...cards('project', 12)] }));
    await fixture.whenStable();
    expect([...el.querySelectorAll('h2')].map((h) => h.textContent)).toEqual([
      'What it is and where it stands',
      'How things work',
    ]);
    expect(el.querySelectorAll('app-memory-row').length).toBe(8 + 2);
    const more = el.querySelector('button');
    expect(more?.textContent.trim()).toBe('4 more');
    more?.click();
    await fixture.whenStable();
    expect(el.querySelectorAll('app-memory-row').length).toBe(12 + 2);
    expect(el.querySelector('button')).toBeNull();
  });

  it('needs no heading for one type, and hides no single row', async () => {
    const el = await open();
    request().flush(page({ memories: cards('feedback', 9) }));
    await fixture.whenStable();
    expect(el.querySelector('h2')).toBeNull();
    expect(el.querySelectorAll('app-memory-row').length).toBe(9);
  });

  it('says in a sentence who reads it and what it is close to', async () => {
    const el = await open();
    request().flush(
      page({
        memories: cards('project', 1),
        readers: ['boats', 'maps', 'hills', 'rain'].map((session, i) => ({
          session,
          reads: 9 - i,
        })),
        near: [
          { subject: 'boats', links: 5 },
          { subject: 'with you', links: 2 },
        ],
      }),
    );
    await fixture.whenStable();
    expect(el.querySelector('.facts')?.textContent.replace(/\s+/g, ' ').trim()).toBe(
      '1 memory. Read most by boats, maps and hills. Close to boats, with you.',
    );
    expect([...el.querySelectorAll('.facts a')].map((a) => a.getAttribute('href'))).toEqual([
      '/s/boats',
      '/s/with%20you',
    ]);
  });

  it('tells a subject that is not there from a server that did not answer', async () => {
    let el = await open();
    request().flush(null, { status: 404, statusText: 'Not Found' });
    await fixture.whenStable();
    expect(el.textContent).toContain('Nothing is known under this name');
    fixture.componentRef.setInput('subject', 'river');
    await fixture.whenStable();
    TestBed.inject(HttpTestingController)
      .expectOne('/api/subject/river')
      .flush(null, { status: 502, statusText: 'Bad Gateway' });
    await fixture.whenStable();
    el = fixture.nativeElement as HTMLElement;
    expect(el.textContent).toContain("didn't answer");
  });
});

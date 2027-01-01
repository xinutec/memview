import { beforeEach, describe, expect, it } from 'vitest';
import { provideZonelessChangeDetection } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { provideRouter } from '@angular/router';

import { MemoryView } from './memory-view';
import { Card, MemoryPage } from './models';
import { routes } from './app.routes';
import { first } from './testing';

const card = (name: string, subject: string): Card => ({
  name,
  title: name,
  description: '',
  subject,
  mtype: 'project',
  reads: 0,
  created: null,
});

function page(extra: Partial<MemoryPage> = {}): MemoryPage {
  return {
    ...card('project_alpha', 'river'),
    title: 'The first one',
    modified: null,
    written_by: null,
    readers: [],
    near: [],
    written: null,
    html: '<p>Body.</p>',
    ...extra,
  };
}

describe('MemoryView', () => {
  let fixture: ComponentFixture<MemoryView>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [MemoryView],
      providers: [
        provideZonelessChangeDetection(),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes),
      ],
    }).compileComponents();
    fixture = TestBed.createComponent(MemoryView);
  });

  async function load(body: MemoryPage): Promise<HTMLElement> {
    fixture.componentRef.setInput('name', 'project_alpha');
    await fixture.whenStable();
    TestBed.inject(HttpTestingController).expectOne('/api/memory/project_alpha').flush(body);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('says who wrote it and when it changed, and neither when it is not known', async () => {
    const el = await load(page({ written_by: 'hardware', modified: '2026-12-27T09:00:00Z' }));
    expect(el.querySelector('.meta')?.textContent.replace(/\s+/g, ' ').trim()).toBe(
      'Written by hardware. Changed 27 December 2026.',
    );
  });

  it('shows no line of facts when there are none', async () => {
    const el = await load(page());
    expect(el.querySelector('.meta')).toBeNull();
  });

  it('keeps what the author wrote where plain words stand in its place', async () => {
    const el = await load(page({ description: 'Where it runs.', written: 'river: <b>HUB</b>' }));
    expect(el.querySelector('.lead')?.textContent).toBe('Where it runs.');
    expect(el.querySelector('.text .written')?.textContent).toBe('river: HUB');
  });

  it('leads to its subject', async () => {
    const el = await load(page());
    expect(el.querySelector('.subject')?.getAttribute('href')).toBe('/s/river');
  });

  it('counts what it is connected to by subject, and lists one when it is tapped', async () => {
    const el = await load(
      page({ near: [card('a', 'boats'), card('b', 'river'), card('c', 'river')] }),
    );
    const chips = [...el.querySelectorAll('mat-chip-option')];
    expect(chips.map((chip) => chip.textContent.replace(/\s+/g, ' ').trim())).toEqual([
      'river 2',
      'boats 1',
    ]);
    expect(el.querySelectorAll('app-memory-row').length).toBe(0);
    first(chips).querySelector('button')?.click();
    await fixture.whenStable();
    const rows = [...el.querySelectorAll('app-memory-row a')].map((a) => a.getAttribute('href'));
    expect(rows).toEqual(['/m/b', '/m/c']);
  });
});

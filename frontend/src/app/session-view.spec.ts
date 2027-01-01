import { beforeEach, describe, expect, it } from 'vitest';
import { provideZonelessChangeDetection } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { provideRouter } from '@angular/router';

import { routes } from './app.routes';
import { Card, SessionPage } from './models';
import { SessionView } from './session-view';

const card = (name: string, subject: string, reads: number): Card => ({
  name,
  title: name,
  description: '',
  subject,
  mtype: 'project',
  reads,
  created: null,
});

describe('SessionView', () => {
  let fixture: ComponentFixture<SessionView>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [SessionView],
      providers: [
        provideZonelessChangeDetection(),
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes),
      ],
    }).compileComponents();
    fixture = TestBed.createComponent(SessionView);
  });

  async function open(page: SessionPage): Promise<HTMLElement> {
    fixture.componentRef.setInput('session', 'boats');
    TestBed.tick();
    TestBed.inject(HttpTestingController).expectOne('/api/session/boats').flush(page);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }
  const words = (el: HTMLElement, of: string) =>
    el.querySelector(of)?.textContent.replace(/\s+/g, ' ').trim();

  it('says what it reads most about, by reads and not by memories', async () => {
    const el = await open({
      name: 'boats',
      works_in: ['boats', 'maps'],
      last: '2030-01-02T10:00:00Z',
      memories: [
        card('a', 'river', 9),
        card('b', 'rain', 2),
        card('c', 'rain', 2),
        card('d', 'hills', 3),
        card('e', 'wind', 1),
      ],
    });
    expect(words(el, '.about')).toBe('Most about river, rain and hills.');
    expect(words(el, '.facts')).toBe(
      '5 memories. Lately works in boats and maps. Last seen 2 January.',
    );
  });

  it('keeps its list beside a memory opened from it', async () => {
    const el = await open({
      name: 'boats',
      works_in: [],
      last: '',
      memories: [card('project_river', 'river', 1)],
    });
    expect(words(el, '.facts')).toBe('1 memory.');
    expect(el.querySelector('app-memory-row a')?.getAttribute('href')).toBe(
      '/m/project_river?session=boats',
    );
  });
});

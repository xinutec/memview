import {
  ApplicationConfig,
  provideBrowserGlobalErrorListeners,
  provideZonelessChangeDetection,
} from '@angular/core';
import { provideHttpClient, withFetch, withInterceptors } from '@angular/common/http';
import {
  ActivatedRouteSnapshot,
  BaseRouteReuseStrategy,
  RouteReuseStrategy,
  provideRouter,
  withComponentInputBinding,
  withViewTransitions,
} from '@angular/router';
import { Injectable } from '@angular/core';

import { routes } from './app.routes';
import { traceAndRenew } from './host';
import { WIDE } from './wide';

/**
 * A conversation's view is built afresh for each session, never handed the next
 * one's id: it holds that session's scroll, draft and pictures. Only the list
 * beside a conversation goes from one to another without the list page between.
 */
@Injectable()
class FreshPerSession extends BaseRouteReuseStrategy {
  override shouldReuseRoute(future: ActivatedRouteSnapshot, now: ActivatedRouteSnapshot): boolean {
    return super.shouldReuseRoute(future, now) && future.params['id'] === now.params['id'];
  }
}

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideZonelessChangeDetection(),
    // Every request: the failure it handles belongs to the transport — see [[traceAndRenew]].
    provideHttpClient(withFetch(), withInterceptors([traceAndRenew])),
    // Route params bind to component inputs (`:id` → `SessionView.id`), so the URL
    // is the source of truth for which session is open.
    provideRouter(
      routes,
      withComponentInputBinding(),
      // The list moving between the page and the side: the browser morphs the
      // element both name `sessions` (styles.scss). Only on a screen that starts
      // wide: a skipped transition still holds each navigation for a frame, and
      // a phone changes screens as it always has.
      ...(matchMedia(WIDE).matches
        ? [
            withViewTransitions({
              skipInitialTransition: true,
              onViewTransitionCreated: ({ transition }) => {
                if (!matchMedia(WIDE).matches) transition.skipTransition();
              },
            }),
          ]
        : []),
    ),
    { provide: RouteReuseStrategy, useClass: FreshPerSession },
  ],
};

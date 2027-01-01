import { ActivatedRouteSnapshot, BaseRouteReuseStrategy } from '@angular/router';

/**
 * A screen with several addresses is kept from one to the next. The router keeps a
 * screen only while its route is the same one, so the map, a subject and a memory
 * would each be built again, and a list gone back to would start at its top.
 */
export class SameScreen extends BaseRouteReuseStrategy {
  override shouldReuseRoute(next: ActivatedRouteSnapshot, now: ActivatedRouteSnapshot): boolean {
    return (
      super.shouldReuseRoute(next, now) ||
      (next.component !== null && next.component === now.component)
    );
  }
}

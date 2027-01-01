import { Component, inject, input, linkedSignal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { MatFormFieldModule } from '@angular/material/form-field';
import { MatIconModule } from '@angular/material/icon';
import { MatInputModule } from '@angular/material/input';
import { Router } from '@angular/router';

/** Where a word is asked for; what it finds is at its own address. */
@Component({
  selector: 'app-search-box',
  imports: [FormsModule, MatFormFieldModule, MatIconModule, MatInputModule],
  templateUrl: './search-box.html',
  styleUrl: './search-box.scss',
})
export class SearchBox {
  private readonly router = inject(Router);

  /** What was searched for last. */
  readonly q = input<string>();
  protected readonly typed = linkedSignal(() => this.q() ?? '');

  protected search(): void {
    const q = this.typed().trim();
    if (q) void this.router.navigate(['/search'], { queryParams: { q } });
  }
}

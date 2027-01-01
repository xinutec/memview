import { Component, input } from '@angular/core';
import { RouterLink } from '@angular/router';

/** The names a sentence ends with, each leading to its page: "river, boats and maps." */
@Component({
  selector: 'app-names',
  imports: [RouterLink],
  templateUrl: './names.html',
  styleUrl: './names.scss',
})
export class Names {
  readonly names = input.required<readonly string[]>();
  /** The address their pages are under. */
  readonly under = input.required<'/s' | '/by'>();
}

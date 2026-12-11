import { Clipboard } from '@angular/cdk/clipboard';
import {
  ApplicationRef,
  Component,
  ComponentRef,
  DestroyRef,
  Directive,
  ElementRef,
  EnvironmentInjector,
  afterRenderEffect,
  createComponent,
  inject,
  input,
  signal,
} from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';

/** How long the button says it copied. */
const SAID_MS = 1500;

/** The button in a code block's corner: copies the block's code, exactly. */
@Component({
  selector: 'app-copy-button',
  imports: [MatButtonModule, MatIconModule],
  templateUrl: './copy-button.html',
})
export class CopyButton {
  /** Read when tapped, not when made: what the block holds then is what is meant. */
  readonly code = input.required<() => string>();
  protected readonly copied = signal(false);
  private readonly clipboard = inject(Clipboard);
  private said?: ReturnType<typeof setTimeout>;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.said));
  }

  protected copy(): void {
    if (!this.clipboard.copy(this.code()())) return;
    this.copied.set(true);
    clearTimeout(this.said);
    this.said = setTimeout(() => this.copied.set(false), SAID_MS);
  }
}

/**
 * A copy button on every code block of the markdown this element shows. The
 * markdown arrives through `[innerHTML]`, whose sanitiser removes any button, so
 * the button is a component put beside each block once it is on the page; and
 * made again whenever the markdown is, which while an answer streams is often.
 * Give it the text being rendered, so it knows when that is.
 */
@Directive({ selector: '[appCodeCopy]' })
export class CodeCopy {
  readonly appCodeCopy = input<string | undefined>();
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly app = inject(ApplicationRef);
  private readonly environment = inject(EnvironmentInjector);
  private made: ComponentRef<CopyButton>[] = [];

  constructor() {
    afterRenderEffect({
      write: () => {
        this.appCodeCopy();
        this.place();
      },
    });
    inject(DestroyRef).onDestroy(() => this.clear());
  }

  private place(): void {
    this.clear();
    for (const pre of Array.from(this.host.nativeElement.querySelectorAll('pre'))) {
      // Beside the block, not in it: a selection of the code must not pick up
      // the button's icon name.
      const block = document.createElement('div');
      block.className = 'code';
      pre.replaceWith(block);
      block.append(pre);
      const button = createComponent(CopyButton, { environmentInjector: this.environment });
      button.setInput('code', () => code(pre));
      this.app.attachView(button.hostView);
      const node: unknown = button.location.nativeElement;
      if (node instanceof HTMLElement) block.append(node);
      this.made.push(button);
    }
  }

  private clear(): void {
    for (const button of this.made) button.destroy();
    this.made = [];
  }
}

/** The code a block holds, without the newline `marked` ends every block with. */
export function code(pre: HTMLElement): string {
  return (pre.textContent ?? '').replace(/\n$/, '');
}

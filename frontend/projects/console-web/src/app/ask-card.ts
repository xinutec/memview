import { Component, computed, inject, input, output, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';

import { Asks } from './asks';
import { type Change, type Questioned, pending } from './models';
import { type Question, choiceOf } from './questions';

/** A question the session is asking, or asked: the choices, and then the answer. */
@Component({
  selector: 'app-ask-card',
  templateUrl: './ask-card.html',
  styleUrl: './ask-card.scss',
  imports: [MatButtonModule],
})
export class AskCard {
  readonly entry = input.required<Questioned>();
  readonly diff = output<Change>();
  /** Open the command's sheet, which shows what it is predicted to change. */
  readonly parse = output();

  protected readonly predicted = computed(() => {
    const entry = this.entry();
    return entry.kind === 'tool' && !!entry.hunks?.length;
  });

  protected readonly command = computed(() => {
    const does = this.entry().does;
    return does?.kind === 'bash' ? does : undefined;
  });
  /** What is approved: a command itself, never only the sentence that names it. */
  protected readonly asked = computed(() => this.command()?.command ?? this.entry().text);

  protected readonly asks = inject(Asks);
  /**
   * This question while it is still answerable, else null: the one place a card's
   * entry becomes an `Unanswered`, so the compiler, not the markup, keeps a
   * decided question from being answered again.
   */
  private readonly open = computed(() => {
    const entry = this.entry();
    return pending(entry) ? entry : null;
  });

  protected readonly choice = computed(() =>
    this.entry().allowed ? choiceOf(this.entry().reply) : '',
  );
  protected readonly verdict = computed(() => {
    const entry = this.entry();
    if (entry.settling) return 'sent — not taken up yet';
    if (!entry.questions) return entry.allowed ? 'allowed' : 'refused';
    if (!entry.allowed) return 'skipped';
    return entry.reply?.response?.trim() ? 'replied' : 'answered';
  });
  protected readonly words = computed(() => this.asks.words(this.entry()));
  protected readonly replying = computed(() => this.asks.replying(this.entry()));
  protected readonly ready = computed(() => this.asks.ready(this.entry()));
  /** A single single-choice question answers on the tap; anything else needs a send. */
  protected readonly needsSending = computed(() => {
    const questions = this.entry().questions ?? [];
    return this.replying() || questions.length > 1 || (questions[0]?.multiSelect ?? false);
  });

  protected picked(question: Question, label: string): boolean {
    const chosen = this.asks.answers(this.entry())[question.question];
    return Array.isArray(chosen) ? chosen.includes(label) : chosen === label;
  }

  protected note(question: Question): string {
    return this.asks.notes(this.entry())[question.question] ?? '';
  }

  protected notable(question: Question): boolean {
    return this.asks.noteOpen(this.entry(), question);
  }

  protected pick(question: Question, label: string): void {
    const open = this.open();
    if (open) this.asks.pick(open, question, label);
  }

  protected jot(question: Question, text: string): void {
    this.asks.jot(this.entry(), question, text);
  }

  protected addNote(question: Question): void {
    this.asks.openNote(this.entry(), question);
  }

  protected say(text: string): void {
    this.asks.say(this.entry(), text);
  }

  protected answer(): void {
    const open = this.open();
    if (open) this.asks.answer(open);
  }

  /** Whether the password field holds anything. */
  protected readonly typed = signal(false);

  /** Send what was typed, and clear the field. */
  protected run(secret: HTMLInputElement): void {
    this.sudo(secret.value);
    secret.value = '';
    this.typed.set(false);
  }

  protected sudo(password: string | null): void {
    const open = this.open();
    if (open) this.asks.sudo(open, password);
  }

  protected decide(allow: boolean): void {
    const open = this.open();
    if (open) this.asks.decide(open, allow);
  }
}

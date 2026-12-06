import { OperationError } from './client';
import { ProtocolError, type UUID } from './protocol';
import { QUESTION_CHUNK_BYTES, type PendingQuestion, type QuestionSubmission, type QuestionSummary } from './pane-questions';

export interface QuestionRequestScope { current?: () => boolean; sent?: () => void }

export interface QuestionPort {
  subscribeQuestions(scope?: QuestionRequestScope): Promise<QuestionSummary[]>;
  listQuestions(scope?: QuestionRequestScope): Promise<QuestionSummary[]>;
  readQuestion(entry: QuestionSummary, scope?: QuestionRequestScope): Promise<PendingQuestion>;
  readQuestionMedia(entry: PendingQuestion, media: number, offset: number, scope?: QuestionRequestScope): Promise<Uint8Array>;
  respondQuestion(entry: PendingQuestion, answers?: QuestionSubmission, scope?: QuestionRequestScope): Promise<void>;
}

export interface QuestionView {
  rows: readonly QuestionSummary[];
  selected: UUID | null;
  form: PendingQuestion | null;
  busy: boolean;
  feedback: string | null;
}

function errorCode(error: unknown): string {
  if (error instanceof OperationError) return error.code;
  return error instanceof ProtocolError ? 'invalid_request' : 'unavailable';
}

function expired(code: string): boolean {
  return code === 'not_found' || code === 'run_changed';
}

function cancellable<T>(work: Promise<T>, signal: AbortSignal): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const abort = () => reject(signal.reason);
    signal.addEventListener('abort', abort, { once: true });
    if (signal.aborted) abort();
    void work.then(resolve, reject).finally(() => signal.removeEventListener('abort', abort));
  });
}

export class QuestionScreen {
  private generation = 0;
  private connected = false;
  private subscribed = false;
  private dirty = false;
  private listing = false;
  private reading = false;
  private sending = false;
  private dismissed = new Set<UUID>();
  private rows: QuestionSummary[] = [];
  private selected: UUID | null = null;
  private selection = 0;
  private form: PendingQuestion | null = null;
  private feedback: string | null = null;

  constructor(private readonly port: QuestionPort, private readonly observe: (view: QuestionView) => void) {}

  get suggestion(): UUID | null {
    if (this.selected || this.sending) return null;
    return this.rows.find(row => !this.dismissed.has(row.id))?.id ?? null;
  }

  private publish(): void {
    this.observe({ rows: this.rows, selected: this.selected, form: this.form, busy: this.sending, feedback: this.feedback });
  }

  start(): void {
    if (this.connected) return;
    this.connected = true;
    const generation = this.generation;
    void this.subscribe(generation);
  }

  reset(): void {
    this.generation++;
    this.connected = false;
    this.subscribed = false;
    this.dirty = false;
    this.listing = false;
    this.reading = false;
    this.sending = false;
    this.dismissed.clear();
    this.rows = [];
    this.clearSelection();
    this.feedback = null;
    this.publish();
  }

  changed(): void {
    if (!this.connected) return;
    this.dirty = true;
    void this.refresh(this.generation);
  }

  private async subscribe(generation: number): Promise<void> {
    try {
      const rows = await this.port.subscribeQuestions();
      if (generation !== this.generation) return;
      this.subscribed = true;
      this.adopt(rows);
      await this.refresh(generation);
    } catch (error) {
      if (generation !== this.generation) return;
      this.feedback = errorCode(error);
      this.publish();
    }
  }

  private async refresh(generation: number): Promise<void> {
    if (!this.subscribed || this.listing || !this.dirty) return;
    this.listing = true;
    try {
      while (generation === this.generation && this.dirty) {
        this.dirty = false;
        try {
          const rows = await this.port.listQuestions();
          if (generation !== this.generation) return;
          this.adopt(rows);
        } catch (error) {
          if (generation !== this.generation) return;
          this.feedback = errorCode(error);
          this.publish();
        }
      }
    } finally {
      if (generation === this.generation) this.listing = false;
    }
  }

  private adopt(rows: QuestionSummary[]): void {
    const ids = new Set(rows.map(row => row.id));
    for (const id of this.dismissed) {
      if (!ids.has(id)) this.dismissed.delete(id);
    }
    this.rows = rows;
    if (this.selected && !ids.has(this.selected)) {
      this.clearSelection();
      this.feedback = 'question_closed';
    }
    this.publish();
  }

  private clearSelection(): void {
    this.selection++;
    this.selected = null;
    this.form = null;
  }

  open(id: UUID): void {
    if (this.sending || this.selected === id || !this.rows.some(row => row.id === id)) return;
    this.selection++;
    this.selected = id;
    this.form = null;
    this.feedback = null;
    this.publish();
    void this.read(this.generation);
  }

  close(): void {
    if (!this.selected || this.sending) return;
    this.dismissed.add(this.selected);
    this.clearSelection();
    this.feedback = null;
    this.publish();
  }

  private async read(generation: number): Promise<void> {
    if (this.reading) return;
    this.reading = true;
    try {
      while (generation === this.generation && this.selected && !this.form) {
        const row = this.rows.find(item => item.id === this.selected);
        if (!row) return;
        const selection = this.selection;
        try {
          const pending = await this.port.readQuestion(row);
          if (generation !== this.generation) return;
          if (selection !== this.selection) continue;
          this.form = pending;
          this.publish();
        } catch (error) {
          if (generation !== this.generation) return;
          if (selection !== this.selection) continue;
          const code = errorCode(error);
          if (expired(code)) {
            this.remove(row.id);
            this.changed();
          } else {
            this.dismissed.add(row.id);
            this.clearSelection();
            this.feedback = code;
            this.publish();
          }
          return;
        }
      }
    } finally {
      if (generation === this.generation) this.reading = false;
    }
  }

  private remove(id: UUID, feedback = 'question_closed'): void {
    this.rows = this.rows.filter(item => item.id !== id);
    if (this.selected === id) this.clearSelection();
    this.feedback = feedback;
    this.publish();
  }

  async loadMedia(item: PendingQuestion, id: number, signal: AbortSignal): Promise<Blob> {
    const generation = this.generation;
    const selection = this.selection;
    const medium = item.presentation?.media[id];
    if (!medium) throw new ProtocolError();
    const current = () => {
      signal.throwIfAborted();
      if (this.form !== item || generation !== this.generation || selection !== this.selection) {
        throw new OperationError('stale_connection');
      }
    };
    current();
    const bytes = new Uint8Array(medium.bytes);
    let offset = 0;
    do {
      current();
      const chunk = await cancellable(this.port.readQuestionMedia(item, id, offset), signal);
      current();
      if (chunk.length !== Math.min(medium.bytes - offset, QUESTION_CHUNK_BYTES)) throw new ProtocolError();
      bytes.set(chunk, offset);
      offset += chunk.length;
    } while (offset < medium.bytes);
    return new Blob([bytes], { type: medium.mime });
  }

  async respond(item: PendingQuestion, answers?: QuestionSubmission): Promise<void> {
    if (this.sending || this.form !== item) return;
    this.sending = true;
    this.feedback = null;
    this.publish();
    const generation = this.generation;
    const id = item.question.id;
    try {
      await this.port.respondQuestion(item, answers);
      if (generation !== this.generation) return;
      this.remove(id, answers === undefined ? 'question_cancelled' : 'question_answered');
    } catch (error) {
      if (generation !== this.generation) return;
      const code = errorCode(error);
      if (expired(code)) {
        this.remove(id);
        this.changed();
      } else if (this.form === item) {
        this.feedback = code;
      }
    } finally {
      if (generation === this.generation) {
        this.sending = false;
        this.publish();
      }
    }
  }
}

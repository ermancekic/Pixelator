/** Keyboard, mouse, touch buttons and gamepad as one set of held and pressed actions. */
export type Action = 'left' | 'right' | 'up' | 'down' | 'jump' | 'fire';
const KEYS: Record<string, Action> = {
  ArrowLeft: 'left',
  KeyA: 'left',
  ArrowRight: 'right',
  KeyD: 'right',
  ArrowDown: 'down',
  KeyS: 'down',
  ArrowUp: 'up',
  KeyW: 'up',
  Space: 'jump',
  KeyZ: 'jump',
  KeyC: 'jump',
  KeyX: 'fire',
  KeyJ: 'fire',
  KeyK: 'jump',
  ControlLeft: 'fire',
  ShiftLeft: 'fire',
  Enter: 'fire',
};

export class Input {
  active = false;
  device: 'keys' | 'touch' | 'pad' = matchMedia('(pointer: coarse)').matches ? 'touch' : 'keys';
  /** Pointer position on the canvas in CSS pixels while the mouse aims. */
  pointer: { x: number; y: number } | null = null;
  private readonly held = new Map<string, Action>();
  private readonly presses = new Set<Action>();
  private mouseDown = false;
  private padHeld = new Set<Action>();

  constructor(canvas: HTMLElement, touch: HTMLElement) {
    addEventListener('keydown', event => {
      const action = KEYS[event.code];
      if (!this.active || !action || (event.ctrlKey && event.code !== 'ControlLeft') || event.metaKey || event.altKey)
        return;
      event.preventDefault();
      this.device = 'keys';
      if (!event.repeat) {
        this.presses.add(action);
        if (action === 'up') this.presses.add('jump');
      }
      this.held.set(event.code, action);
    });
    addEventListener('keyup', event => this.held.delete(event.code));
    addEventListener('blur', () => this.release());
    canvas.addEventListener('pointerdown', event => {
      if (!this.active || event.pointerType !== 'mouse') return;
      if (event.button === 0) {
        this.mouseDown = true;
        this.presses.add('fire');
      }
      this.aim(event, canvas);
    });
    addEventListener('pointerup', event => {
      if (event.pointerType === 'mouse') this.mouseDown = false;
    });
    canvas.addEventListener('pointermove', event => {
      if (event.pointerType === 'mouse') this.aim(event, canvas);
    });
    for (const button of touch.querySelectorAll<HTMLElement>('[data-action]')) {
      const id = 'touch-' + button.dataset.action;
      const action = button.dataset.action as Action;
      const down = (event: Event) => {
        event.preventDefault();
        this.device = 'touch';
        if (!this.held.has(id)) this.presses.add(action);
        this.held.set(id, action);
        button.classList.add('held');
      };
      const up = (event: Event) => {
        event.preventDefault();
        this.held.delete(id);
        button.classList.remove('held');
      };
      button.addEventListener('pointerdown', event => {
        button.setPointerCapture?.(event.pointerId);
        down(event);
      });
      for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) button.addEventListener(type, up);
      button.addEventListener('contextmenu', event => event.preventDefault());
    }
    // Sliding the thumb between left and right keeps running.
    const pad = touch.querySelector<HTMLElement>('.touch-move');
    pad?.addEventListener('pointermove', event => {
      const over = document
        .elementFromPoint(event.clientX, event.clientY)
        ?.closest<HTMLElement>('.touch-move [data-action]');
      if (!over || !event.pressure) return;
      for (const button of pad.querySelectorAll<HTMLElement>('[data-action]')) {
        const id = 'touch-' + button.dataset.action;
        if (button === over) {
          this.held.set(id, button.dataset.action as Action);
          button.classList.add('held');
        } else {
          this.held.delete(id);
          button.classList.remove('held');
        }
      }
    });
  }

  private aim(event: PointerEvent, canvas: HTMLElement): void {
    const box = canvas.getBoundingClientRect();
    this.pointer = { x: event.clientX - box.left, y: event.clientY - box.top };
  }
  release(): void {
    this.held.clear();
    this.presses.clear();
    this.mouseDown = false;
    this.padHeld.clear();
  }
  /** Whether the shot follows the mouse. */
  get aiming(): boolean {
    return this.mouseDown && !!this.pointer;
  }
  is(action: Action): boolean {
    if (action === 'fire' && this.mouseDown) return true;
    if (this.padHeld.has(action)) return true;
    for (const held of this.held.values()) if (held === action) return true;
    return false;
  }
  take(action: Action): boolean {
    return this.presses.delete(action);
  }

  poll(): void {
    const pad = navigator.getGamepads?.().find(item => item?.connected);
    if (!pad) return;
    const now = new Set<Action>();
    const [x, y] = pad.axes;
    const on = (index: number) => pad.buttons[index]?.pressed;
    if (x < -0.35 || on(14)) now.add('left');
    if (x > 0.35 || on(15)) now.add('right');
    if (y < -0.5 || on(12)) now.add('up');
    if (y > 0.5 || on(13)) now.add('down');
    if (on(0) || on(1)) now.add('jump');
    if (on(2) || on(3) || on(7) || on(5)) now.add('fire');
    for (const action of now)
      if (!this.padHeld.has(action) && this.active) {
        this.presses.add(action);
        this.device = 'pad';
      }
    this.padHeld = now;
  }
}

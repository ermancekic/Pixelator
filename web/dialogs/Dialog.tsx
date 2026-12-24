import { createContext, useContext, useEffect, useEffectEvent, useRef } from 'react';
import type { ReactNode } from 'react';
import { IconButton } from '../icons';

const FIELDS =
  'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href]';

/** What every dialog needs from the editor. */
export interface DialogControl {
  /** Whether the dialog has to stay open until its request is done. */
  locked: boolean;
  close: () => void;
  /** Called after the dialog is gone. */
  returnFocus: () => void;
}
const Control = createContext<Pick<DialogControl, 'locked' | 'close'>>({ locked: false, close: () => {} });

/**
 * A window over the editor. Escape and a click beside it close it, Tab stays inside it. The element with the ID
 * `<name>-title` names it.
 */
export function Dialog({
  name,
  className = '',
  backdropClassName = '',
  control: { locked, close, returnFocus },
  children,
}: {
  name: string;
  className?: string;
  backdropClassName?: string;
  control: DialogControl;
  children: ReactNode;
}) {
  const modal = useRef<HTMLElement>(null);
  const keydown = useEffectEvent((event: KeyboardEvent) => {
    if (event.key === 'Escape' && !locked) {
      event.preventDefault();
      close();
    }
    if (event.key !== 'Tab') return;
    const fields = [...modal.current!.querySelectorAll<HTMLElement>(FIELDS)];
    const at = fields.indexOf(window.document.activeElement as HTMLElement);
    const leaves = at < 0 || at === (event.shiftKey ? 0 : fields.length - 1);
    if (!leaves) return;
    event.preventDefault();
    (event.shiftKey ? fields.at(-1) : fields[0])?.focus();
  });
  const closed = useEffectEvent(returnFocus);
  useEffect(() => {
    window.addEventListener('keydown', keydown);
    return () => {
      window.removeEventListener('keydown', keydown);
      closed();
    };
  }, []);
  return (
    <div
      className={['modal-backdrop', backdropClassName].filter(Boolean).join(' ')}
      onMouseDown={event => {
        if (event.target === event.currentTarget && !locked) close();
      }}
    >
      <section
        ref={modal}
        className={['modal', className].filter(Boolean).join(' ')}
        role="dialog"
        aria-modal="true"
        aria-labelledby={`${name}-title`}
      >
        <Control value={{ locked, close }}>{children}</Control>
      </section>
    </div>
  );
}

/** The head of a dialog with its close button; `children` hold the title. */
export function DialogHeading({
  className = 'shortcuts-heading',
  closeLabel,
  children,
  ...button
}: {
  className?: string;
  closeLabel: string;
  children: ReactNode;
  autoFocus?: boolean;
  type?: 'button';
}) {
  const { locked, close } = useContext(Control);
  return (
    <div className={className}>
      {children}
      <IconButton icon="close" label={closeLabel} disabled={locked} onClick={close} {...button} />
    </div>
  );
}

/** The error of the dialog's last request. */
export function FormError({ message }: { message: string }) {
  if (!message) return null;
  return (
    <p className="form-error" role="alert">
      {message}
    </p>
  );
}

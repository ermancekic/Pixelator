import { useRef, useState } from 'react';

const NOTICE_MS = 4500;

export type Messages = ReturnType<typeof useMessages>;

/** What the editor tells the user: an error that stays until it is closed, and a notice that goes away by itself. */
export function useMessages() {
  const [error, setError] = useState('');
  const [notice, setNotice] = useState('');
  const timer = useRef(0);
  const flash = (message: string) => {
    window.clearTimeout(timer.current);
    setNotice(message);
    timer.current = window.setTimeout(() => setNotice(''), NOTICE_MS);
  };
  return { error, setError, notice, flash };
}

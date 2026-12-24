import { useCallback, useRef, useState } from 'react';
import type { SetStateAction } from 'react';

/**
 * State with a ref that always holds the newest value. Code that goes on after a request reads the ref, because the
 * value of the render it started in may be out of date by then. Listeners use useEffectEvent instead.
 */
export function useLiveState<T>(initial: T) {
  const [value, setValue] = useState(initial);
  const now = useRef(value);
  const set = useCallback((next: SetStateAction<T>) => {
    now.current = next instanceof Function ? next(now.current) : next;
    setValue(now.current);
  }, []);
  return [value, set, now] as const;
}

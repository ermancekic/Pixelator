import { useLiveState } from './useLiveState';
import type { Messages } from './useMessages';

export type Activity = ReturnType<typeof useActivity>;

/** Whether the editor is saving or loading. Only one change runs at a time. */
export function useActivity({ setError }: Messages) {
  const [busy, setBusy, busyNow] = useLiveState(false);
  const [loading, setLoading, loadingNow] = useLiveState(true);

  /** Runs a change unless another one is still running, and shows its error. Clears the last error first. */
  const run = async <T>(work: () => Promise<T>, { keepError = false } = {}): Promise<T | undefined> => {
    if (busyNow.current) return;
    setBusy(true);
    if (!keepError) setError('');
    try {
      return await work();
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return {
    busy,
    loading,
    setLoading,
    run,
    isBusy: () => busyNow.current,
    isOccupied: () => busyNow.current || loadingNow.current,
  };
}

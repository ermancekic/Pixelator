/** Saves one item after the other while more may arrive. Each builds on the one before, so a failed save drops the rest. */
export function createSaveQueue<T>() {
  let waiting: T[] = [];
  let running = false;
  return {
    /** Whether a save is under way; what is added now is saved after it. */
    running: () => running,
    empty: () => !waiting.length,
    add: (item: T) => {
      waiting.push(item);
    },
    clear: () => {
      waiting = [];
    },
    /** Saves until nothing waits any more. `save` tells whether it worked. */
    drain: async (save: (item: T) => Promise<boolean>) => {
      running = true;
      try {
        for (let item = waiting.shift(); item !== undefined; item = waiting.shift())
          if (!(await save(item))) waiting = [];
      } finally {
        running = false;
      }
    },
  };
}

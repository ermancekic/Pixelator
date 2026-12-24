import { expect, it } from 'vitest';
import { createSaveQueue } from '../web/save-queue.js';

/** A service that answers when the test says so. */
function slowService() {
  const asked: string[] = [];
  let answer: (saved: boolean) => void = () => {};
  return {
    asked,
    save: (item: string) => {
      asked.push(item);
      return new Promise<boolean>(resolve => (answer = resolve));
    },
    answer: async (saved: boolean) => {
      answer(saved);
      await new Promise(resolve => setTimeout(resolve));
    },
  };
}

it('saves what arrives during a save afterwards, in order and one at a time', async () => {
  const queue = createSaveQueue<string>();
  const service = slowService();
  queue.add('first');
  const done = queue.drain(service.save);
  queue.add('second');
  queue.add('third');
  expect(service.asked).toEqual(['first']);
  expect([queue.running(), queue.empty()]).toEqual([true, false]);
  await service.answer(true);
  expect(service.asked).toEqual(['first', 'second']);
  await service.answer(true);
  await service.answer(true);
  await done;
  expect(service.asked).toEqual(['first', 'second', 'third']);
  expect([queue.running(), queue.empty()]).toEqual([false, true]);
});

it('drops what was drawn on top of a save that failed and works again afterwards', async () => {
  const queue = createSaveQueue<string>();
  const service = slowService();
  queue.add('lost');
  const done = queue.drain(service.save);
  queue.add('on top');
  await service.answer(false);
  await done;
  expect(service.asked).toEqual(['lost']);
  await expect(queue.drain(() => Promise.reject(new Error('unused')))).resolves.toBeUndefined();
  queue.add('broken');
  await expect(queue.drain(() => Promise.reject(new Error('bug')))).rejects.toThrow('bug');
  expect(queue.running()).toBe(false);
});

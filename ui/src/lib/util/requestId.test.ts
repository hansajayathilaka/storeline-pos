import { describe, expect, it } from 'vitest';
import { RequestIds } from './requestId';

const make = () => {
  let n = 0;
  return new RequestIds(() => `id-${++n}`);
};
const lost = () => Promise.reject(new Error('connection lost'));
const echo = (id: string) => Promise.resolve(id);

describe('RequestIds (CLAUDE.md rule 9)', () => {
  it('a retry of the same request keeps its id until it works, then a new one starts', async () => {
    const ids = make();
    const body = { amount: 1 };
    await expect(ids.send('post', body, lost)).rejects.toThrow('connection lost');
    expect(await ids.send('post', { ...body }, echo)).toBe('id-1');
    // The same amount once more is a second, intended posting.
    expect(await ids.send('post', body, echo)).toBe('id-2');
  });

  it('a changed request gets a new id', async () => {
    const ids = make();
    await ids.send('post', { amount: 1 }, lost).catch(() => undefined);
    expect(await ids.send('post', { amount: 2 }, echo)).toBe('id-2');
  });

  it('two presses at once share the id, and slots do not mix', async () => {
    const ids = make();
    const both = await Promise.all([ids.send('a', 1, echo), ids.send('a', 1, echo)]);
    expect(both).toEqual(['id-1', 'id-1']);
    ids.idFor('a', 1);
    expect(ids.idFor('b', 1)).toBe('id-3');
    ids.done('a');
    expect(ids.idFor('a', 1)).toBe('id-4');
  });
});

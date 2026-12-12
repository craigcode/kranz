import assert from 'node:assert/strict';
import { once } from 'node:events';
import { test } from 'node:test';
import { server } from './mock-server.mjs';

test('mock mission creation and controls accept only typed config fields', async (t) => {
  server.listen(0, '127.0.0.1');
  t.after(() => server.close());
  await once(server, 'listening');
  const url = `http://127.0.0.1:${server.address().port}/api/missions`;
  const post = (path, data) => fetch(url + path, {
    method: 'POST',
    headers: { 'x-kranz-token': 'mock', 'content-type': 'application/json' },
    body: JSON.stringify(data),
  });
  const create = (config) => post('', { goal: 'fixture', config });
  const created = await create({ worker: { model: 'fixture', backend: 'codex' } });
  assert.equal(created.status, 201);
  const { id } = await created.json();
  const change = (patch) => post(`/${id}/control`, { kind: 'config-change', patch });
  const state = async () => (await fetch(`${url}/${id}/state`)).json();
  assert.equal((await change({ worker: { maxTurns: 7 }, skipScrutiny: true })).status, 202);
  const before = await state();
  assert.equal(before.config.worker.model, 'fixture');
  assert.equal(before.config.worker.backend, 'codex');
  assert.equal(before.config.worker.maxTurns, 7);
  assert.equal(before.config.skipScrutiny, true);
  for (const invalid of [
    { unknown: true },
    { ['__proto__']: {} },
    { worker: { constructor: {} } },
    { skipScrutiny: false, worker: { model: {} } },
    { denyPatterns: [42] },
  ]) {
    assert.equal((await create(invalid)).status, 400);
    assert.equal((await change(invalid)).status, 400);
  }
  assert.deepEqual(await state(), before);
  const other = await (await create({})).json();
  const { config } = await (await fetch(`${url}/${other.id}/state`)).json();
  assert.equal(config.worker.model, 'sonnet');
  assert.equal(config.skipScrutiny, false);
});

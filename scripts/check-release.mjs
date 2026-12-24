// Starts an unpacked release the way a user would and fails when a part is missing.
// With the start program of the npm package it goes through that one.
// Usage: node scripts/check-release.mjs <folder> [<cli.mjs of pixelator-mcp>]
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createInterface } from 'node:readline';

const folder = resolve(process.argv[2]); const executable = join(folder, process.platform === 'win32' ? 'pixelator.exe' : 'pixelator'); const home = mkdtempSync(join(tmpdir(), 'pixelator-check-'));
const env = { ...process.env, PORT: '4999', LOCALAPPDATA: home, XDG_DATA_HOME: home, HOME: home }; delete env.PIXELATOR_ROOT; delete env.PIXELATOR_DATA_DIR;
const launcher = process.argv[3] && resolve(process.argv[3]);
const start = args => spawn(launcher ? process.execPath : executable, launcher ? [launcher, ...args] : args, { env, cwd: tmpdir(), stdio: ['pipe', 'pipe', 'inherit'] });
const lines = child => createInterface({ input: child.stdout })[Symbol.asyncIterator]();
const stop = child => new Promise(done => { child.once('exit', done); child.kill(); });
const watchdog = setTimeout(() => { console.error('No answer within a minute.'); process.exit(1); }, 60000);

for (const name of ['LICENSE', 'README.txt', 'THIRD-PARTY-LICENSES.txt']) assert.ok(existsSync(join(folder, name)), name);
assert.match(readFileSync(join(folder, 'THIRD-PARTY-LICENSES.txt'), 'utf8'), /react [\s\S]*rusqlite /);

const app = start(launcher ? ['editor'] : []); await lines(app).next();
const page = await (await fetch('http://127.0.0.1:4999/')).text(); assert.match(page, /id="root"/);
const script = /src="([^"]+\.js)"/.exec(page)[1]; assert.equal((await fetch(new URL(script, 'http://127.0.0.1:4999/'))).status, 200);
const health = await (await fetch('http://127.0.0.1:4999/api/health')).json(); assert.ok(health.dataDir.startsWith(home), health.dataDir);
await stop(app);

const agent = start(launcher ? [] : ['stdio']); const replies = lines(agent); let id = 0;
const call = async (method, params) => { agent.stdin.write(JSON.stringify({ jsonrpc: '2.0', id: ++id, method, params }) + '\n'); const reply = JSON.parse((await replies.next()).value); assert.equal(reply.error, undefined, JSON.stringify(reply.error)); return reply.result; };
await call('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'check', version: '1' } });
agent.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\n');
const { tools } = await call('tools/list', {}); assert.ok(tools.length >= 25, `${tools.length} tools`);
const created = await call('tools/call', { name: 'create_project', arguments: { name: 'Check' } }); assert.notEqual(created.isError, true); assert.match(JSON.stringify(created.content), /project_/);
await stop(agent);

clearTimeout(watchdog); rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
console.log(`${folder}: editor, ${tools.length} MCP tools and data folder work.`);

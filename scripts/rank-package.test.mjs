import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

test('refuses to package the ranking UI onto the historical backend without its native command', () => {
  const root = fileURLToPath(new URL('../', import.meta.url));
  const original = path.join(root, 'handoff', 'reader-base.exe');
  const digest = () => createHash('sha256').update(fs.readFileSync(original)).digest('hex');
  const before = digest();
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'mudu-native-guard-'));
  const output = path.join(directory, 'candidate.exe');
  try {
    const result = spawnSync(process.execPath, [path.join(root, 'scripts', 'update-installed-layout.mjs'),
      '--original', original, '--output', output], { cwd: root, encoding: 'utf8', windowsHide: true });
    assert.equal(result.error, undefined);
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /Native backend does not contain get_bilibili_rank/);
    assert.equal(fs.existsSync(output), false);
    assert.equal(digest(), before);
  } finally {
    if (fs.existsSync(output)) fs.unlinkSync(output);
    fs.rmdirSync(directory);
  }
});

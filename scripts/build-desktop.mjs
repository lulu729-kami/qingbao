/** Build a complete native backend before embedding the current UI.
 * The historical handoff/reader-base.exe lacks get_bilibili_rank and must not
 * be used to ship newer native commands. This script never stops a running app
 * or replaces the user's active executable/database.
 */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';

const root = fileURLToPath(new URL('../', import.meta.url));
const classic = path.join(root, 'handoff', 'classic-dist', 'index.html');
if (process.platform !== 'win32') throw new Error('This desktop release targets Windows.');
if (!fs.existsSync(classic)) throw new Error('Missing handoff/classic-dist: keep the preserved classic UI assets.');

function run(script, args) {
  const result = spawnSync(process.execPath, [script, ...args], {
    cwd: root, env: process.env, stdio: 'inherit', windowsHide: true,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`Build step failed (${result.status}): ${path.basename(script)}`);
}

run(path.join(root, 'node_modules', '@tauri-apps', 'cli', 'tauri.js'), [
  'build', '--no-bundle', '--config', path.join(root, 'src-tauri', 'tauri.native-base.conf.json'),
]);

const native = path.join(root, 'src-tauri', 'target', 'release', 'mudu.exe');
const bytes = fs.readFileSync(native);
for (const command of ['get_bilibili_rank', 'ai_recent_entries', 'update_subscription', 'fetch_briefing_sources']) {
  if (!bytes.includes(Buffer.from(command))) throw new Error(`Native build is missing ${command}`);
}
const base = path.join(root, 'handoff', 'reader-native-base.exe');
fs.copyFileSync(native, base);
const release = path.join(root, 'release', '暮读-修复版-20261203');
fs.mkdirSync(release, { recursive: true });
run(path.join(root, 'scripts', 'update-installed-layout.mjs'), [
  '--original', base, '--output', path.join(release, 'mudu.exe'),
]);
fs.copyFileSync(path.join(root, 'src-tauri', 'WebView2Loader.dll'), path.join(release, 'WebView2Loader.dll'));
console.log(`Desktop candidate: ${path.join(release, 'mudu.exe')}`);
console.log('Close the running reader before deploying this candidate. Keep the adjacent DLL.');

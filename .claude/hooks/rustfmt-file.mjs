// PostToolUse (Edit|Write|MultiEdit): tự format file .rs vừa sửa bằng rustfmt.
import { readFileSync, existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
const file = input.tool_response?.filePath || input.tool_input?.file_path;
if (!file || !file.endsWith('.rs') || !existsSync(file)) process.exit(0);

const cargoBin = process.env.CARGO_HOME ? path.join(process.env.CARGO_HOME, 'bin') : 'D:\\data\\rust\\cargo\\bin';
const rustfmt = existsSync(path.join(cargoBin, 'rustfmt.exe')) ? path.join(cargoBin, 'rustfmt.exe') : 'rustfmt';
const env = { ...process.env, RUSTUP_HOME: process.env.RUSTUP_HOME || 'D:\\data\\rust\\rustup' };

const r = spawnSync(rustfmt, ['--edition', '2021', file], { encoding: 'utf8', env });
if (r.error) process.exit(0); // chưa cài rustfmt: bỏ qua, không chặn
if (r.status !== 0) {
  process.stderr.write(`rustfmt báo lỗi cú pháp ở ${file}:\n${(r.stderr || '').slice(0, 2000)}`);
  process.exit(2); // đưa lỗi về cho Claude sửa ngay
}

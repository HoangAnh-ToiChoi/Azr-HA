// Stop: nếu có file .rs thay đổi, chạy cargo fmt --check và cargo test trước khi Claude được báo xong.
import { readFileSync, existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import path from 'node:path';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
if (input.stop_hook_active) process.exit(0); // tránh vòng lặp: đã chặn một lần rồi

const root = process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd();
const run = (cmd, args, opts = {}) => spawnSync(cmd, args, { cwd: root, encoding: 'utf8', ...opts });

const changed = run('git', ['status', '--porcelain', '--', '*.rs']).stdout?.trim();
if (!changed) process.exit(0);

const cargoBin = process.env.CARGO_HOME ? path.join(process.env.CARGO_HOME, 'bin') : 'D:\\data\\rust\\cargo\\bin';
const cargo = existsSync(path.join(cargoBin, 'cargo.exe')) ? path.join(cargoBin, 'cargo.exe') : 'cargo';
const env = {
  ...process.env,
  RUSTUP_HOME: process.env.RUSTUP_HOME || 'D:\\data\\rust\\rustup',
  CARGO_HOME: process.env.CARGO_HOME || 'D:\\data\\rust\\cargo',
  PATH: `${cargoBin};${process.env.PATH}`,
};
const say = (msg) => process.stdout.write(JSON.stringify({ systemMessage: msg }));
const block = (reason) => {
  process.stdout.write(JSON.stringify({ decision: 'block', reason }));
  process.exit(0);
};

const fmt = run(cargo, ['fmt', '--all', '--', '--check'], { env });
if (fmt.error) { say('Chưa tìm thấy cargo: bỏ qua kiểm tra Rust.'); process.exit(0); }
if (fmt.status !== 0) block(`cargo fmt --check chưa sạch. Chạy cargo fmt --all rồi kiểm lại.\n${fmt.stdout.slice(0, 1500)}`);

// rustc tự tìm link.exe qua vswhere, nên chỉ cần máy có gói VC Tools.
const vswhere = 'C:\\Program Files (x86)\\Microsoft Visual Studio\\Installer\\vswhere.exe';
const vcTools = existsSync(vswhere)
  && run(vswhere, ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath']).stdout?.trim();
const hasLinker = Boolean(vcTools) || run('where', ['link.exe']).status === 0;
if (!hasLinker) {
  say('Chưa có Visual Studio C++ Build Tools: chỉ kiểm được format, CHƯA chạy được cargo test. Phải nói rõ điều này với sếp khi báo cáo.');
  process.exit(0);
}

const test = run(cargo, ['test', '--locked', '--workspace'], { env, timeout: 540000 });
if (test.status !== 0) {
  const out = `${test.stdout}\n${test.stderr}`;
  block(`cargo test --workspace đang ĐỎ. Sửa cho xanh trước khi báo sếp.\n${out.slice(-3000)}`);
}
say('cargo fmt + cargo test --workspace: xanh.');

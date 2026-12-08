// PreToolUse (Edit|Write|MultiEdit|NotebookEdit): chặn sửa file được bảo vệ theo CLAUDE.md.
import { readFileSync } from 'node:fs';
import path from 'node:path';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
const file = input.tool_input?.file_path || input.tool_input?.notebook_path;
if (!file) process.exit(0);

const root = path.resolve(process.env.CLAUDE_PROJECT_DIR || input.cwd || process.cwd());
const rel = path.relative(root, path.resolve(root, file)).split(path.sep).join('/');
if (rel.startsWith('..')) process.exit(0); // ngoài dự án: không phải việc của hook này

const allowed = [/^floorplan\/architecture\.json$/, /^floorplan\/descriptions\//, /^floorplan\/recent-work\.json$/];
const blocked = [
  [/^LICENSE\.md$/i, 'giấy phép của tác giả gốc'],
  [/^SECURITY\.md$/i, 'chính sách bảo mật của tác giả gốc'],
  [/^legal\//, 'giấy phép bên thứ ba'],
  [/^(docs\/)?assets\//, 'ảnh, font, icon'],
  [/^site\//, 'trang ủng hộ của bản gốc'],
  [/^packaging\//, 'công thức bộ cài'],
  [/^\.github\//, 'CI của bản gốc'],
  [/^build\.ps1$/, 'script đóng gói'],
  [/(^|\/)Cargo\.lock$/, 'chỉ để cargo tự cập nhật'],
  [/^\.claude\/skills\//, 'skill cài từ bên ngoài'],
  [/^floorplan\//, 'file sinh tự động của Floorplan'],
  [/^target\//, 'thư mục build'],
];

if (allowed.some((re) => re.test(rel))) process.exit(0);
const hit = blocked.find(([re]) => re.test(rel));
if (hit) {
  process.stderr.write(`Chặn sửa ${rel} (${hit[1]}). Theo CLAUDE.md, file này không được sửa: dừng lại và hỏi sếp trước.\n`);
  process.exit(2);
}

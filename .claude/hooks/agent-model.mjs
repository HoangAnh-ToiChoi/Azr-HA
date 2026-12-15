// PreToolUse (Agent): sếp's workflow (15/12/2026). The main session (Opus) reads the
// code and decides; it delegates deep digging to Haiku (read-only investigation) and
// implementation to Sonnet. A spawned agent must name its model: haiku or sonnet.
// Forks inherit the main model and are not covered.
import { readFileSync } from 'node:fs';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
const t = input.tool_input || {};
const model = String(t.model || '').toLowerCase();
if (t.subagent_type !== 'fork' && !['haiku', 'sonnet'].includes(model)) {
  process.stderr.write(
    'Chặn agent: theo CLAUDE.md, agent phải ghi rõ model.\n' +
      '  - model: "haiku"  → đào sâu, điều tra chỗ khả nghi (chỉ đọc).\n' +
      '  - model: "sonnet" → làm theo spec đã chốt phạm vi.\n' +
      'Opus (phiên chính) tự đọc code, viết spec, kiểm kết quả.\n',
  );
  process.exit(2);
}

// PreToolUse (Bash|PowerShell): the user's machine gets a new Azr build ONLY through
// scripts/install-gate.ps1, which measures smoothness (minimize fly, queue hover, island)
// and RAM/CPU on the real machine and rolls back on failure. Any other command that
// copies, unpacks or moves files into the install folder is blocked.
import { readFileSync } from 'node:fs';

const input = JSON.parse(readFileSync(0, 'utf8') || '{}');
const cmd = String(input.tool_input?.command || '');
const target = /D:[\\/]+DATA[\\/]+Azr(?![\\/]*\.prev)/i;
const writes = /(Copy-Item|Move-Item|Expand-Archive|\bcp\b|\bmv\b|\bunzip\b|\bxcopy\b|\brobocopy\b|\btar\b|Set-Content|Out-File|>)/i;

if (target.test(cmd) && writes.test(cmd) && !/install-gate\.ps1/i.test(cmd)) {
  process.stderr.write(
    'Chặn cài Azr ngoài cổng kiểm. Theo CLAUDE.md, bản build chỉ được cài bằng:\n' +
      '  powershell -File scripts\\install-gate.ps1 -Zip <đường dẫn zip>\n' +
      'Cổng đo độ mượt + RAM/CPU trên máy thật, trượt thì tự trả bản cũ.\n',
  );
  process.exit(2);
}

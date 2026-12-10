export interface DiffLine {
  kind: "ctx" | "add" | "del";
  oldLine: number | null;
  newLine: number | null;
  text: string;
}

export function computeLineDiff(before: string, after: string): DiffLine[] {
  const a = before.replaceAll("\r\n", "\n").split("\n");
  const b = after.replaceAll("\r\n", "\n").split("\n");

  const m = a.length;
  const n = b.length;

  // Bounded DP for config files (<= 8 KiB)
  const dp: Uint16Array[] = Array.from({ length: m + 1 }, () => new Uint16Array(n + 1));
  for (let i = m - 1; i >= 0; i--) {
    const row = dp[i];
    const nextRow = dp[i + 1];
    if (!row || !nextRow) continue;
    for (let j = n - 1; j >= 0; j--) {
      if (a[i] === b[j]) {
        row[j] = (nextRow[j + 1] ?? 0) + 1;
      } else {
        row[j] = Math.max(nextRow[j] ?? 0, row[j + 1] ?? 0);
      }
    }
  }

  const lines: DiffLine[] = [];
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    if (a[i] === b[j]) {
      lines.push({ kind: "ctx", oldLine: i + 1, newLine: j + 1, text: a[i] ?? "" });
      i++;
      j++;
    } else if ((dp[i + 1]?.[j] ?? 0) >= (dp[i]?.[j + 1] ?? 0)) {
      lines.push({ kind: "del", oldLine: i + 1, newLine: null, text: a[i] ?? "" });
      i++;
    } else {
      lines.push({ kind: "add", oldLine: null, newLine: j + 1, text: b[j] ?? "" });
      j++;
    }
  }
  while (i < m) {
    lines.push({ kind: "del", oldLine: i + 1, newLine: null, text: a[i] ?? "" });
    i++;
  }
  while (j < n) {
    lines.push({ kind: "add", oldLine: null, newLine: j + 1, text: b[j] ?? "" });
    j++;
  }
  return lines;
}

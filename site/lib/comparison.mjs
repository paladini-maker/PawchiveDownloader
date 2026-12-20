// Reads docs/COMPARISON.md, so the website's comparison page always shows the
// same tables as the repository. Each table becomes { id, title, lead, head,
// rows }, and the tools, the legend and "Left out on purpose" come along.
import { readFileSync } from 'node:fs';

const slug = (s) =>
  s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '');

const cells = (line) =>
  line
    .trim()
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((c) => c.trim());

/** Joins wrapped Markdown lines into paragraphs and list items. */
function blocks(lines) {
  const out = [];
  let cur = null;
  for (const raw of lines) {
    const line = raw.trimEnd();
    if (!line.trim()) {
      cur = null;
      continue;
    }
    if (/^- /.test(line)) {
      cur = { kind: 'item', text: line.slice(2).trim() };
      out.push(cur);
    } else if (cur && (cur.kind === 'item' ? /^\s+\S/.test(line) : true)) {
      cur.text += ` ${line.trim()}`;
    } else {
      cur = { kind: 'para', text: line.trim() };
      out.push(cur);
    }
  }
  return out;
}

export function readComparison(path) {
  const text = readFileSync(path, 'utf8');
  const parts = text.split(/^## /m);
  const introLines = parts[0].split('\n').slice(1);
  const intro = blocks(introLines);

  const tools = intro
    .filter((b) => b.kind === 'item')
    .map((b) => {
      const m = b.text.match(/^\*\*(?:\[([^\]]+)\]\(([^)]+)\)|([^*]+))\*\*\s*(.*)$/s);
      // "(this app, 2.3.0): desktop app..." loses its prefix: the name says it.
      const about = m?.[4].replace(/^(\([^)]*\))?:\s*/, '').trim();
      return m ? { name: m[1] ?? m[3], url: m[2] ?? null, about } : null;
    })
    .filter(Boolean);
  const paras = intro.filter((b) => b.kind === 'para').map((b) => b.text);

  const sections = [];
  let leftOut = [];
  for (const part of parts.slice(1)) {
    const [titleLine, ...rest] = part.split('\n');
    const title = titleLine.trim();
    const tableLines = rest.filter((l) => l.trim().startsWith('|'));
    const other = blocks(rest.filter((l) => !l.trim().startsWith('|')));
    if (!tableLines.length) {
      leftOut = other.filter((b) => b.kind === 'item').map((b) => b.text);
      continue;
    }
    const [head, , ...body] = tableLines.map(cells);
    sections.push({
      id: slug(title),
      title,
      lead: other.filter((b) => b.kind === 'para').map((b) => b.text),
      head: head.slice(1),
      rows: body.map((r) => ({ label: r[0], cells: r.slice(1) })),
    });
  }
  return { paras, tools, sections, leftOut };
}

/** Every piece of text on the page that a translation has to cover. */
export function comparisonStrings(doc) {
  const out = new Set();
  for (const p of doc.paras) out.add(p);
  for (const t of doc.tools) out.add(t.about);
  for (const s of doc.sections) {
    out.add(s.title);
    for (const p of s.lead) out.add(p);
    for (const r of s.rows) {
      out.add(r.label);
      for (const c of r.cells) {
        const plain = c.replace(/\*\*/g, '');
        if (!['Yes', 'Partly', '-', ''].includes(plain)) out.add(plain);
      }
    }
  }
  for (const l of doc.leftOut) out.add(l);
  return [...out];
}

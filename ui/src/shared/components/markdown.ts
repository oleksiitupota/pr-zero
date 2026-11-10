// A small markdown reader for untrusted text. It only ever produces plain data:
// raw HTML in the input stays text, and links are never turned into navigation.

export type Inline =
  | InlineText
  | InlineCode
  | InlineStrong
  | InlineEmphasis
  | InlineLink;

export type InlineText = { kind: 'text'; text: string };
export type InlineCode = { kind: 'code'; text: string };
export type InlineStrong = { kind: 'strong'; text: string };
export type InlineEmphasis = { kind: 'emphasis'; text: string };
export type InlineLink = { kind: 'link'; text: string; href: string };

export type Block = ParagraphBlock | HeadingBlock | CodeBlock | ListBlock;

export type ParagraphBlock = { kind: 'paragraph'; inlines: Inline[] };
export type HeadingBlock = { kind: 'heading'; inlines: Inline[] };
export type CodeBlock = { kind: 'code'; text: string };
export type ListBlock = { kind: 'list'; ordered: boolean; items: Inline[][] };

const FENCE = /^\s*```/;
const HEADING = /^#{1,6}\s+(.*)$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d+[.)]\s+(.*)$/;
// Order matters: code first, so markers inside code stay literal.
const INLINE = /`([^`\n]+)`|\*\*([^*\n]+)\*\*|\*([^*\n]+)\*|\[([^\]\n]+)\]\(([^)\s]+)\)/g;

export function parseMarkdown(source: string): Block[] {
  const blocks: Block[] = [];
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  let paragraph: string[] = [];
  const flush = () => {
    if (paragraph.length > 0) {
      blocks.push({ kind: 'paragraph', inlines: parseInline(paragraph.join(' ')) });
      paragraph = [];
    }
  };

  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index] ?? '';
    if (FENCE.test(line)) {
      flush();
      const code: string[] = [];
      index += 1;
      while (index < lines.length && !FENCE.test(lines[index] ?? '')) {
        code.push(lines[index] ?? '');
        index += 1;
      }
      blocks.push({ kind: 'code', text: code.join('\n') });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      flush();
      blocks.push({ kind: 'heading', inlines: parseInline(heading[1] ?? '') });
      continue;
    }
    const item = BULLET.exec(line) ?? NUMBERED.exec(line);
    if (item) {
      flush();
      const ordered = !BULLET.test(line);
      const last = blocks[blocks.length - 1];
      const inlines = parseInline(item[1] ?? '');
      if (last?.kind === 'list' && last.ordered === ordered) {
        last.items.push(inlines);
      } else {
        blocks.push({ kind: 'list', ordered, items: [inlines] });
      }
      continue;
    }
    if (line.trim() === '') {
      flush();
      continue;
    }
    paragraph.push(line.trim());
  }
  flush();
  return blocks;
}

export function parseInline(text: string): Inline[] {
  const inlines: Inline[] = [];
  // Neighbouring literal pieces are joined, so plain text is always one node.
  const pushText = (piece: string) => {
    const last = inlines[inlines.length - 1];
    if (last?.kind === 'text') {
      last.text += piece;
    } else {
      inlines.push({ kind: 'text', text: piece });
    }
  };
  let cursor = 0;
  for (const match of text.matchAll(INLINE)) {
    const start = match.index;
    if (start > cursor) {
      pushText(text.slice(cursor, start));
    }
    const [whole, code, strong, emphasis, label, href] = match;
    if (code !== undefined) {
      inlines.push({ kind: 'code', text: code });
    } else if (strong !== undefined) {
      inlines.push({ kind: 'strong', text: strong });
    } else if (emphasis !== undefined) {
      inlines.push({ kind: 'emphasis', text: emphasis });
    } else if (label !== undefined && href !== undefined && isSafeLink(href)) {
      inlines.push({ kind: 'link', text: label, href });
    } else {
      pushText(whole);
    }
    cursor = start + whole.length;
  }
  if (cursor < text.length) {
    pushText(text.slice(cursor));
  }
  return inlines;
}

/** Only plain https links are shown as links; everything else stays literal text. */
export function isSafeLink(href: string): boolean {
  try {
    return new URL(href).protocol === 'https:';
  } catch {
    return false;
  }
}

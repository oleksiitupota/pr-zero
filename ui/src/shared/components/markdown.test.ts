import { describe, expect, it } from 'vitest';
import { isSafeLink, parseInline, parseMarkdown, type Block, type Inline } from './markdown';

function allText(blocks: Block[]): string {
  const inlineText = (inlines: Inline[]) => inlines.map((inline) => inline.text).join('');
  return blocks
    .map((block) => {
      if (block.kind === 'code') return block.text;
      if (block.kind === 'list') return block.items.map(inlineText).join('\n');
      return inlineText(block.inlines);
    })
    .join('\n');
}

describe('parseMarkdown', () => {
  it('reads paragraphs, headings, lists and code fences', () => {
    const blocks = parseMarkdown('# Title\n\nFirst line\nsame paragraph.\n\n- one\n- two\n\n1. first\n\n```ts\nconst a = 1;\n```\n');
    expect(blocks.map((block) => block.kind)).toEqual(['heading', 'paragraph', 'list', 'list', 'code']);
    expect(blocks[1]).toEqual({ kind: 'paragraph', inlines: [{ kind: 'text', text: 'First line same paragraph.' }] });
    expect(blocks[2]).toMatchObject({ ordered: false, items: [[{ text: 'one' }], [{ text: 'two' }]] });
    expect(blocks[3]).toMatchObject({ ordered: true });
    expect(blocks[4]).toEqual({ kind: 'code', text: 'const a = 1;' });
  });

  it('keeps raw HTML and scripts as plain text', () => {
    const hostile = '<script>alert(1)</script>\n\n<img src=x onerror="alert(2)">\n\n<a href="javascript:alert(3)">x</a>';
    const blocks = parseMarkdown(hostile);
    expect(blocks.every((block) => block.kind === 'paragraph')).toBe(true);
    expect(allText(blocks)).toContain('<script>alert(1)</script>');
    const kinds = blocks.flatMap((block) => (block.kind === 'paragraph' ? block.inlines : [])).map((inline) => inline.kind);
    expect(kinds).toEqual(['text', 'text', 'text']);
  });

  it('does not close a fence early on hostile content', () => {
    const blocks = parseMarkdown('```\n<b>bold</b>\n# not a heading\n```');
    expect(blocks).toEqual([{ kind: 'code', text: '<b>bold</b>\n# not a heading' }]);
  });
});

describe('parseInline', () => {
  it('reads code, strong, emphasis and https links', () => {
    expect(parseInline('Use `a*b` and **bold** or *soft*, see [docs](https://example.com/x).')).toEqual([
      { kind: 'text', text: 'Use ' },
      { kind: 'code', text: 'a*b' },
      { kind: 'text', text: ' and ' },
      { kind: 'strong', text: 'bold' },
      { kind: 'text', text: ' or ' },
      { kind: 'emphasis', text: 'soft' },
      { kind: 'text', text: ', see ' },
      { kind: 'link', text: 'docs', href: 'https://example.com/x' },
      { kind: 'text', text: '.' },
    ]);
  });

  it('leaves unsafe links as literal text', () => {
    for (const href of ['javascript:alert(1)', 'http://example.com', 'file:///etc/passwd', 'data:text/html,x', 'tauri://localhost']) {
      const source = `[click](${href})`;
      expect(parseInline(source)).toEqual([{ kind: 'text', text: source }]);
      expect(isSafeLink(href)).toBe(false);
    }
    expect(isSafeLink('https://github.com/a/b/pull/1')).toBe(true);
  });
});

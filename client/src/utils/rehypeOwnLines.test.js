import { describe, it, expect } from 'vitest';
import { rehypeOwnLines } from './rehypeOwnLines';

const text = (value) => ({ type: 'text', value });
const img = { type: 'element', tagName: 'img', properties: {}, children: [] };
const run = (...children) => {
  const tree = { type: 'root', children: [{ type: 'element', tagName: 'p', children }] };
  rehypeOwnLines()(tree);
  return tree.children[0].children.map((n) => (n.type === 'text' ? n.value : 'IMG'));
};

describe('rehypeOwnLines', () => {
  it('drops the space or line break beside an attachment', () => {
    expect(run(text('above '), img, text(' '), img, text('\nbelow'))).toEqual(['above', 'IMG', 'IMG', 'below']);
    expect(run(text('above\n'), img, text(' \n '), img)).toEqual(['above', 'IMG', 'IMG']);
  });

  it('keeps blank lines someone typed, and text without attachments', () => {
    expect(run(img, text('\n\nbelow'))).toEqual(['IMG', '\nbelow']);
    expect(run(text(' a \n b '))).toEqual([' a \n b ']);
  });
});

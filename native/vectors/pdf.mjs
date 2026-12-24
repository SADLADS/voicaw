// Today's PDFs for tests (client/src/services/pdf/testPdfs.js), for native/pdf's.
import { copyFileSync, writeFileSync } from 'node:fs';
import { makeHostilePdf, makePdf } from '../../client/src/services/pdf/testPdfs.js';

const data = new URL('./data/', import.meta.url);
writeFileSync(new URL('pages.pdf', data), makePdf({ pages: 12, outline: true }));
writeFileSync(new URL('hostile.pdf', data), makeHostilePdf());
copyFileSync(new URL('../../client/src/services/pdf/fixtures/locked.pdf', import.meta.url), new URL('locked.pdf', data));

// Forms within forms, ten in each: a small file that takes for ever to draw. All of it, or only the first
// of three pages, which the others mustn't wait for.
for (const [name, pages] of [['endless', 1], ['stuck', 3]]) {
  const id = 4 + 2 * pages; // of the first object after the pages
  const objects = Array.from({ length: 12 }, (_, i) => {
    const text = i === 11 ? '0 0 10 10 re f' : Array(10).fill('/X Do').join(' ');
    const next = i === 11 ? '' : `/Resources << /XObject << /X ${id + 1 + i} 0 R >> >>`;
    return `<< /Type /XObject /Subtype /Form /BBox [0 0 595 842] ${next} /Length ${text.length} >>\nstream\n${text}\nendstream`;
  });
  const stamp = `/Annots [<< /Type /Annot /Subtype /Stamp /Rect [0 0 595 842] /F 4 /AP << /N ${id} 0 R >> >>]`;
  const annots = (page) => (page === 0 ? stamp : '');
  writeFileSync(new URL(`${name}.pdf`, data), makePdf({ pages, extra: { annots, objects } }));
}

import { audioType } from './audioFile';
import { EPUB_TYPE, isEpub } from './epub';
import { PDF_TYPE, isPdf } from './pdf';

// The type of a file the system gave none: books, PDFs and sounds by their names (their readers
// and player need it), anything else a plain file.
export function typeFromName(name) {
  if (isEpub('', name)) return EPUB_TYPE;
  if (isPdf('', name)) return PDF_TYPE;
  return audioType('', name) ?? 'application/octet-stream';
}

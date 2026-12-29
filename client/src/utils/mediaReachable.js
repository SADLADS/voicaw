// Whether a media URL's data can be had at all. A <video> gives the same "format" error for a
// file it can't decode, a file that's gone (a decrypted copy let go of) and a connection that
// failed, so this tells the first from the rest. Only the start of the answer is waited for.
export async function canReach(url) {
  const attempt = async (init) => {
    const abort = new AbortController();
    const timer = setTimeout(() => abort.abort(), 8000);
    try {
      return await fetch(url, { cache: 'no-store', credentials: 'omit', ...init, signal: abort.signal });
    } finally {
      clearTimeout(timer);
      abort.abort(); // no more of it is wanted
    }
  };
  try {
    return (await attempt()).ok;
  } catch {
    if (!isWebUrl(url)) return false;
  }
  // Another site may not let pages read its files (CORS), though a <video> can play them: an
  // answer of any kind means it's there.
  try {
    await attempt({ mode: 'no-cors' });
    return true;
  } catch {
    return false;
  }
}

export function isWebUrl(url) {
  return /^https?:/i.test(url ?? '');
}

import React, { useContext, useEffect, useRef, useState } from 'react';
import { Icon } from './Icon';
import { faFile, faFilePdf, faDownload, faBook, faBookOpen } from '@fortawesome/free-solid-svg-icons';
import { inOwnStore, parseAttachmentUrl } from '../services/attachmentCrypto';
import {
  discardObjectUrl, loadDecryptedAttachment, getCachedAttachment, loadDecryptedPoster, getCachedPoster,
} from '../services/attachmentCache';
import { canReach } from '../utils/mediaReachable';
import { canStream, streamUrl, isStreamUrl, streamFailed, releaseStream } from '../services/videoStream';
import { saveAttachment } from '../services/attachmentSave';
import { formatBytes } from '../utils/formatBytes';
import { placeholderIdFromUrl } from '../utils/attachmentMarkup';
import { triggerDownload } from '../utils/saveFile';
import { ConfigContext, ImageViewerContext, ReaderContext } from '../contexts';
import { isEpub } from '../utils/epub';
import { isPdf } from '../utils/pdf';
import { playableAudioType } from '../utils/audioFile';
import { positionKeyFor } from '../utils/readerPosition';
import { galleryAround, galleryItemRef } from '../utils/imageGallery';
import { parseGifUrl } from '../utils/gifMarkup';
import { usePrivacyPrefs } from '../utils/privacy';
import { reservedBoxStyle, mediaBoxStyle } from '../utils/mediaBox';
import { MAX_INLINE_IMAGE_BYTES } from '../utils/mediaDimensions';
import { useMediaCover } from '../hooks/useMediaCover';
import { t } from '../i18n';
import VideoPlayer from './VideoPlayer';
import AudioPlayer from './AudioPlayer';
import VoiceMessage from './VoiceMessage';
import MediaCover from './MediaCover';
import SiteMediaGate from './SiteMediaGate';

// `size` and `hasThumbnail`: an image too big to show whole (and with nothing smaller to show)
// is a file to download.
function kindOf(type, size = 0, hasThumbnail = false) {
  if (type?.startsWith('image/')) return size > MAX_INLINE_IMAGE_BYTES && !hasThumbnail ? 'file' : 'image';
  if (type?.startsWith('video/')) return 'video';
  return 'file';
}

// A file box's second line: its size, or how its download is going. `progress` (0 to 1): how
// far its download is, while the app downloads it.
function fileDetail(size, status, progress) {
  if (status === 'loading') {
    return progress != null && progress < 1
      ? t('media.attachment.downloading', { percent: Math.floor(progress * 100) })
      : t('media.attachment.decrypting');
  }
  return status === 'error' ? t('media.attachment.downloadFailed') : formatBytes(size);
}

function DownloadButton({ name, onDownload, status }) {
  return (
    <button
      type="button"
      className="attachment-file-download"
      onClick={onDownload}
      disabled={status === 'loading'}
      title={t('media.attachment.download', { name })}
      aria-label={t('media.attachment.download', { name })}
    >
      <Icon icon={faDownload} />
    </button>
  );
}

// Spans rather than divs throughout: markdown renders images inside <p>.
function FileBox({ name, size, onDownload, status, progress = null }) {
  return (
    <span className="attachment-file">
      <Icon icon={faFile} className="attachment-file-icon" />
      <span className="attachment-file-info">
        <span className="attachment-file-name" title={name}>{name}</span>
        <span className="attachment-file-size">{fileDetail(size, status, progress)}</span>
      </span>
      <DownloadButton name={name} onDownload={onDownload} status={status} />
    </span>
  );
}

// A book (EPUB reader in docs/uploads.md) or a PDF (PDF reader): its cover or first page, if the
// sender's app sent one (the attachment's thumbnail; `coverPending` while it loads), behind a
// cover like an image when it's a spoiler or in an NSFW channel; a PDF's number of `pages` beside
// its size. Read (a book) or Open (a PDF) opens it in its reader (`onRead`, null where there's no
// reader) and the download button saves it.
function DocumentBox({ kind, name, size, pages = null, cover, coverPending, width, height, spoiler, onRead, onDownload, status, progress = null }) {
  const coverLabel = useMediaCover(spoiler);
  const pdf = kind === 'pdf';
  const aspect = width && height ? { aspectRatio: `${width} / ${height}` } : undefined;
  const alt = pdf ? t('media.pdf.preview', { name }) : t('media.epub.cover', { name });
  const picture = cover
    ? <img className="attachment-book-cover" src={cover} alt={alt} style={aspect} />
    : coverPending ? <span className="attachment-book-cover loading" style={aspect} /> : null;
  let detail = fileDetail(size, status, progress);
  if (pages && status !== 'loading' && status !== 'error') detail = t('media.pdf.pagesAndSize', { count: pages, size: detail });
  return (
    <span className={`attachment-file attachment-book${pdf ? ' attachment-pdf' : ''}`}>
      {picture
        ? <MediaCover label={coverLabel} name={name}>{picture}</MediaCover>
        : <Icon icon={pdf ? faFilePdf : faBook} className="attachment-file-icon" />}
      <span className="attachment-file-info">
        <span className="attachment-file-name" title={name}>{name}</span>
        <span className="attachment-file-size">{detail}</span>
        {onRead && (
          <button
            type="button"
            className="attachment-book-read"
            onClick={onRead}
            aria-label={pdf ? t('media.pdf.openName', { name }) : t('media.epub.readName', { name })}
          >
            <Icon icon={faBookOpen} /> {pdf ? t('media.pdf.open') : t('media.epub.read')}
          </button>
        )}
      </span>
      <DownloadButton name={name} onDownload={onDownload} status={status} />
    </span>
  );
}

// Which reader a file opens in, if any: 'epub', 'pdf' or null.
function readerKind(type, name) {
  if (isEpub(type, name)) return 'epub';
  if (isPdf(type, name)) return 'pdf';
  return null;
}

// A book's or PDF's file as a Blob, from a URL of it (a blob: URL of the decrypted file, or the store's).
async function blobAt(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`Download failed (${res.status})`);
  return res.blob();
}

// An image in a message; clicking (or Enter) opens it in the full-screen viewer, along with
// the message's other images. `item` is its gallery item (utils/imageGallery.js).
// `external`: from another site (a GIF, an old plain link), which isn't told where it's shown.
function ViewableImage({ src, item, style, onError, external = false }) {
  const viewer = useContext(ImageViewerContext);
  const { name } = item;
  const referrerPolicy = external ? 'no-referrer' : undefined;
  if (!viewer) return <img className="attachment-media" style={style} src={src} alt={name} onError={onError} referrerPolicy={referrerPolicy} />;
  const open = (e) => viewer.openImage(galleryAround(e.currentTarget));
  return (
    <img
      ref={galleryItemRef(item)}
      data-gallery-item=""
      className="attachment-media viewable"
      style={style}
      src={src}
      alt={name}
      onError={onError}
      referrerPolicy={referrerPolicy}
      role="button"
      tabIndex={0}
      onClick={open}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          open(e);
        }
      }}
    />
  );
}

// An image, behind a cover (MediaCover) if it's a spoiler or in an NSFW channel.
function MediaView({ src, name, size, width, height, spoiler, onDownload, galleryItem }) {
  const [failed, setFailed] = useState(false);
  const cover = useMediaCover(spoiler);
  const style = reservedBoxStyle(width, height);

  if (failed) return <FileBox name={name} size={size} onDownload={onDownload} />;
  return (
    <MediaCover
      label={cover}
      name={name}
      placeholder={<img className="attachment-media" style={style} src={src} alt="" onError={() => setFailed(true)} />}
    >
      <ViewableImage src={src} item={galleryItem} style={style} onError={() => setFailed(true)} />
    </MediaCover>
  );
}

// A video (VideoPlayer), likewise; covered, it's its poster (blurred), without controls.
function VideoView({ spoiler, poster, width, height, ...player }) {
  const cover = useMediaCover(spoiler);
  const placeholder = poster
    ? <img className="attachment-media" style={mediaBoxStyle(width, height)} src={poster} alt="" />
    : <span className="attachment-media attachment-spoiler-blank" style={mediaBoxStyle(width, height)} />;
  return (
    <MediaCover label={cover} name={player.name} placeholder={placeholder}>
      <VideoPlayer poster={poster} width={width} height={height} {...player} />
    </MediaCover>
  );
}

function LocalAttachment({ local, name }) {
  const reader = useContext(ReaderContext);
  const kind = kindOf(local.type, local.size, !!local.thumbnail);
  const download = () => triggerDownload(local.previewUrl, name);
  const readable = readerKind(local.type, name);
  if (readable) {
    const read = reader && (() => reader.openReader({ kind: readable, name, positionKey: null, load: () => blobAt(local.previewUrl) }));
    return (
      <DocumentBox
        kind={readable}
        name={name}
        size={local.size}
        pages={readable === 'pdf' ? local.pages : null}
        cover={local.coverUrl}
        width={local.width}
        height={local.height}
        spoiler={local.spoiler}
        onRead={read}
        onDownload={download}
      />
    );
  }
  if (local.voice) {
    return <VoiceMessage src={local.previewUrl} duration={local.duration} waveform={local.waveform} name={name} onDownload={download} />;
  }
  if (kind === 'file') {
    const box = <FileBox name={name} size={local.size} onDownload={download} />;
    if (!playableAudioType(local.type, name)) return box;
    return <AudioPlayer src={local.previewUrl} duration={local.duration} name={name} size={local.size} onDownload={download} fallback={box} />;
  }
  if (kind === 'video') {
    return (
      <VideoView
        src={local.previewUrl}
        mediaKey={local.previewUrl}
        name={name}
        size={local.size}
        width={local.width}
        height={local.height}
        duration={local.duration}
        spoiler={local.spoiler}
        onDownload={async () => download()}
      />
    );
  }
  return (
    <MediaView
      src={local.previewUrl}
      name={name}
      size={local.size}
      width={local.width}
      height={local.height}
      spoiler={local.spoiler}
      onDownload={download}
      galleryItem={{ src: local.previewUrl, name, size: local.size, width: local.width, height: local.height }}
    />
  );
}

const MEDIA_ERR_NETWORK = 2; // MediaError's: the data stopped coming

// An encrypted video: nothing but its poster is downloaded until it's played. A v2 one is then
// streamed through the service worker (services/videoStream.js), a piece at a time, from
// wherever it's played; an older one (or where streaming isn't available) is downloaded in
// full first.
function EncryptedVideo({ url, meta, name }) {
  const [poster, setPoster] = useState(() => (meta.posterUrl ? getCachedPoster(meta) : null));
  const stream = useRef(null);

  useEffect(() => {
    if (!meta.posterUrl || poster) return undefined;
    let live = true;
    loadDecryptedPoster(meta).then((objectUrl) => live && setPoster(objectUrl), (err) => {
      console.error('Failed to load video poster', err);
    });
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  const loadWhole = (onProgress) => loadDecryptedAttachment(url, meta, onProgress);
  const load = async (onProgress) => {
    const whole = getCachedAttachment(url); // e.g. downloaded to save it
    if (whole) return whole;
    if (meta.version === 2 && await canStream()) {
      releaseStream(stream.current);
      stream.current = streamUrl(meta);
      return stream.current;
    }
    return loadWhole(onProgress);
  };
  // Streaming failed (not the video itself): download it whole instead. The decrypted copy
  // can't be read any more: download it again. null: the video itself is the problem.
  const recover = async (failedSrc, onProgress, code) => {
    if (isStreamUrl(failedSrc)) return await streamFailed(failedSrc) ? loadWhole(onProgress) : null;
    if (code !== MEDIA_ERR_NETWORK && await canReach(failedSrc)) return null;
    discardObjectUrl(failedSrc);
    return loadWhole(onProgress);
  };
  const download = (onProgress) => saveAttachment(url, meta, name, onProgress);

  return (
    <VideoView
      src={getCachedAttachment(url)}
      load={load}
      recover={recover}
      // The player lets go of a streaming URL once nothing plays it (it may play on in the
      // corner after this message has gone).
      release={releaseStream}
      mediaKey={url}
      poster={poster}
      name={name}
      size={meta.size}
      width={meta.width}
      height={meta.height}
      duration={meta.duration}
      spoiler={meta.spoiler}
      onDownload={download}
    />
  );
}

// A voice message (services/voiceMessage.js): downloaded and decrypted whole when it's first
// played (a minute is about 360 KB).
function EncryptedVoice({ url, meta, name }) {
  return (
    <VoiceMessage
      src={getCachedAttachment(url)}
      load={() => loadDecryptedAttachment(url, meta)}
      duration={meta.duration}
      waveform={meta.waveform}
      name={name}
      onDownload={() => saveAttachment(url, meta, name).catch((err) => console.error('Failed to download attachment', err))}
    />
  );
}

// An encrypted sound (`type`, utils/audioFile.js): nothing is downloaded until it's played, then
// it's streamed or downloaded whole like a video. One the browser can't play is a file box.
function EncryptedAudio({ url, meta, name, type }) {
  const typed = { ...meta, type };
  const loadWhole = (onProgress) => loadDecryptedAttachment(url, typed, onProgress);
  const load = async (onProgress) => {
    const whole = getCachedAttachment(url);
    if (whole) return whole;
    return meta.version === 2 && await canStream() ? streamUrl(typed) : loadWhole(onProgress);
  };
  // As EncryptedVideo's.
  const recover = async (failedSrc, code, onProgress) => {
    if (isStreamUrl(failedSrc)) return await streamFailed(failedSrc) ? loadWhole(onProgress) : null;
    if (code !== MEDIA_ERR_NETWORK && await canReach(failedSrc)) return null;
    discardObjectUrl(failedSrc);
    return loadWhole(onProgress);
  };
  return (
    <AudioPlayer
      src={getCachedAttachment(url)}
      load={load}
      recover={recover}
      release={releaseStream}
      duration={meta.duration}
      name={name}
      size={meta.size}
      onDownload={(onProgress) => saveAttachment(url, meta, name, onProgress)}
      fallback={<EncryptedAttachment url={url} meta={meta} name={name} />}
    />
  );
}

// An encrypted book or PDF (`kind` 'epub' or 'pdf'): its cover or first page (the thumbnail,
// `p=`, small, loaded straight away), and the file itself downloaded and decrypted whole when
// it's read or saved.
function EncryptedDocument({ kind, url, meta, name }) {
  const reader = useContext(ReaderContext);
  const [cover, setCover] = useState(() => (meta.posterUrl ? getCachedPoster(meta) : null));
  const [coverFailed, setCoverFailed] = useState(false);
  const [status, setStatus] = useState('idle');
  const [progress, setProgress] = useState(null);

  useEffect(() => {
    if (!meta.posterUrl || cover) return undefined;
    let live = true;
    loadDecryptedPoster(meta).then((objectUrl) => live && setCover(objectUrl), (err) => {
      console.error('Failed to load cover', err);
      if (live) setCoverFailed(true);
    });
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  const download = async () => {
    setProgress(null);
    setStatus('loading');
    try {
      await saveAttachment(url, meta, name, setProgress);
      setStatus('idle');
    } catch (err) {
      console.error('Failed to download attachment', err);
      setStatus('error');
    }
  };
  const read = reader && (() => reader.openReader({
    kind,
    name,
    positionKey: positionKeyFor(meta.fileUrl),
    load: (onProgress) => loadDecryptedAttachment(url, meta, onProgress).then(blobAt),
  }));

  return (
    <DocumentBox
      kind={kind}
      name={name}
      size={meta.size}
      pages={kind === 'pdf' ? meta.pages : null}
      cover={cover}
      coverPending={Boolean(meta.posterUrl) && !cover && !coverFailed}
      width={meta.width}
      height={meta.height}
      spoiler={meta.spoiler}
      onRead={read}
      onDownload={download}
      status={status}
      progress={progress}
    />
  );
}

// What an encrypted image shows in the chat, synchronously if it's at hand: the file itself
// if it's already decrypted (the sender's own, or opened in the viewer), else its thumbnail.
function cachedImage(url, meta) {
  return getCachedAttachment(url) ?? (meta.posterUrl ? getCachedPoster(meta) : null);
}

// A big image has a thumbnail (`p=`) and shows that: the file itself downloads only when it's
// opened in the viewer, saved or copied. If the thumbnail can't be had, the file it is.
function loadShownImage(url, meta) {
  const whole = () => loadDecryptedAttachment(url, meta);
  return meta.posterUrl ? loadDecryptedPoster(meta).catch(whole) : whole();
}

function EncryptedAttachment({ url, meta, name }) {
  const kind = kindOf(meta.type, meta.size, !!meta.posterUrl);
  const covered = Boolean(useMediaCover(meta.spoiler));
  const [state, setState] = useState(() => {
    const cached = kind === 'image' ? cachedImage(url, meta) : getCachedAttachment(url);
    return cached ? { status: 'ready', objectUrl: cached } : { status: 'idle', objectUrl: null };
  });
  const [progress, setProgress] = useState(null);

  // Shows what `loading` resolves to (the file, or an image's thumbnail).
  const load = (loading) => {
    setState((s) => (s.objectUrl ? s : { status: 'loading', objectUrl: null }));
    return loading.then(
      (objectUrl) => {
        setState({ status: 'ready', objectUrl });
        return objectUrl;
      },
      (err) => {
        console.error('Failed to load attachment', err);
        setState({ status: 'error', objectUrl: null });
        return null;
      }
    );
  };

  // Images load as soon as they're rendered; other files only on request.
  useEffect(() => {
    if (kind === 'image' && !state.objectUrl) load(loadShownImage(url, meta));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  // Always the file itself, never the thumbnail. A file box shows how it's going.
  const download = async () => {
    if (kind !== 'file') {
      await saveAttachment(url, meta, name).catch((err) => console.error('Failed to download attachment', err));
      return;
    }
    setProgress(null);
    setState((s) => (s.objectUrl ? s : { status: 'loading', objectUrl: null }));
    try {
      await saveAttachment(url, meta, name, setProgress);
      const objectUrl = getCachedAttachment(url); // a big one isn't kept
      setState({ status: objectUrl ? 'ready' : 'idle', objectUrl });
    } catch (err) {
      console.error('Failed to download attachment', err);
      setState({ status: 'error', objectUrl: null });
    }
  };

  if (kind === 'file') {
    return <FileBox name={name} size={meta.size} onDownload={download} status={state.status} progress={progress} />;
  }
  const galleryItem = { src: url, name, size: meta.size, width: meta.width, height: meta.height, meta };
  if (state.status === 'error') {
    return <FileBox name={name} size={meta.size} onDownload={download} status="error" />;
  }
  if (!state.objectUrl) {
    return (
      <span
        // Still decrypting, but already one of the message's images in the viewer.
        {...(!covered ? { ref: galleryItemRef(galleryItem), 'data-gallery-item': '' } : {})}
        className={`attachment-loading attachment-loading-${kind}`}
        style={reservedBoxStyle(meta.width, meta.height)}
        aria-label={t('media.attachment.loading', { name })}
      />
    );
  }
  return (
    <MediaView
      src={state.objectUrl}
      name={name}
      size={meta.size}
      width={meta.width}
      height={meta.height}
      spoiler={meta.spoiler}
      onDownload={download}
      galleryItem={galleryItem}
    />
  );
}

// GIFs shown since the app was opened, so they stay loaded when the list redraws.
const shownGifs = new Set();

// A GIF from the picker, loaded from Klipy, or a GIF site's link's (`site`: its name; a guild
// link preview, MessageEmbeds). With Settings → Privacy's "Show GIFs straight away" off
// (utils/privacy), a box of its size waits for a tap on Show, so the site learns nothing first.
// In an NSFW channel it's covered too (as a GIF can't be a spoiler): the cover comes off first.
export function GifView({ src, name, width, height, site = null }) {
  const autoLoad = usePrivacyPrefs().gifs;
  const cover = useMediaCover();
  const [shown, setShown] = useState(() => shownGifs.has(src));
  const style = reservedBoxStyle(width, height);
  if (autoLoad || shown) {
    return <ExternalImage src={src} item={{ src, name, width, height }} style={style} />;
  }
  const show = () => {
    shownGifs.add(src);
    setShown(true);
  };
  return (
    <MediaCover label={cover} name={name}>
      <span className="attachment-gif-hidden" style={style}>
        <span className="attachment-gif-hidden-label">{site ? t('media.attachment.gifFromSite', { site }) : t('media.attachment.gifFromKlipy')}</span>
        <button type="button" className="btn btn-secondary" onClick={show} aria-label={t('media.attachment.showGif')}>
          {t('media.attachment.show')}
        </button>
      </span>
    </MediaCover>
  );
}

// Another site's image (a GIF, a plain link, a link preview's: LinkMedia), covered in an NSFW
// channel. `onError`: it didn't load.
export function ExternalImage({ src, item, style, onError }) {
  const cover = useMediaCover();
  return (
    <MediaCover
      label={cover}
      name={item.name}
      placeholder={<img className="attachment-media" style={style} src={src} alt="" referrerPolicy="no-referrer" onError={onError} />}
    >
      <ViewableImage src={src} item={item} style={style} onError={onError} external />
    </MediaCover>
  );
}

// Renders a markdown image (`![alt](src)`) from a message: a draft placeholder in a
// pending message, an encrypted attachment, or a plain image URL (legacy uploads and
// external images).
export default function Attachment({ src, alt, localAttachments }) {
  const name = alt || t('media.attachment.defaultName');
  const s3Endpoint = useContext(ConfigContext)?.s3Endpoint;

  const placeholderId = placeholderIdFromUrl(src);
  if (placeholderId !== null) {
    const local = localAttachments?.[placeholderId];
    return local
      ? <LocalAttachment local={local} name={name} />
      : <span className="attachment-missing">📎 {name}</span>;
  }

  // A GIF from the picker (utils/gifMarkup.js): its size is known, so its box is too.
  const gif = parseGifUrl(src);
  if (gif) return <GifView src={src} name={name} width={gif.width} height={gif.height} />;

  const meta = parseAttachmentUrl(src);
  const ours = inOwnStore(src, s3Endpoint);
  // An encrypted attachment waits for the server's config to say where its files are.
  if (meta && !s3Endpoint) return <span className="attachment-missing">📎 {name}</span>;
  // Another site's picture (or an "attachment" there): held back like any link's picture.
  if (!meta || !ours) {
    return ours
      ? <ExternalImage src={src} item={{ src, name }} />
      : <SiteMediaGate url={src}><ExternalImage src={src} item={{ src, name }} /></SiteMediaGate>;
  }

  if (meta.voice) return <EncryptedVoice url={src} meta={meta} name={name} />;
  const readable = readerKind(meta.type, name);
  if (readable) return <EncryptedDocument kind={readable} url={src} meta={meta} name={name} />;
  if (kindOf(meta.type) === 'video') return <EncryptedVideo url={src} meta={meta} name={name} />;
  const audio = playableAudioType(meta.type, name);
  if (audio) return <EncryptedAudio url={src} meta={meta} name={name} type={audio} />;
  return <EncryptedAttachment url={src} meta={meta} name={name} />;
}

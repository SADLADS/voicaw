import React, { useContext } from 'react';
import { Icon } from './Icon';
import { faBookOpen, faFile } from '@fortawesome/free-solid-svg-icons';
import AudioPlayer from './AudioPlayer';
import VideoPlayer from './VideoPlayer';
import MediaCover from './MediaCover';
import { saveUrlAs } from '../utils/saveFile';
import { mediaBoxStyle } from '../utils/mediaBox';
import { useMediaCover } from '../hooks/useMediaCover';
import { ConfigContext, ImageViewerContext, ReaderContext } from '../contexts';
import { inOwnStore } from '../services/attachmentCrypto';
import { isEpub } from '../utils/epub';
import { isPdf } from '../utils/pdf';
import { playableAudioType } from '../utils/audioFile';
import { canReach } from '../utils/mediaReachable';
import { positionKeyFor } from '../utils/readerPosition';
import { galleryAround, galleryItemRef } from '../utils/imageGallery';
import { t } from '../i18n';

const MEDIA_ERR_NETWORK = 2; // MediaError's: the data stopped coming

function fileSize(bytes) {
  if (bytes < 1024) return t('media.size.bytes', { size: bytes });
  if (bytes < 1024 * 1024) return t('media.size.kilobytes', { size: (bytes / 1024).toFixed(1) });
  return t('media.size.megabytes', { size: (bytes / 1024 / 1024).toFixed(1) });
}

// Files a webhook sent with a message (Discord's `attachments`; plain files in our object store,
// not encrypted, like the rest of a guild): images, videos and sounds inline, anything else a
// download box (a book or PDF in our store with Read or Open beside it). Files whose URL is in `shownElsewhere`
// (an embed's image) are left out. Images and videos are covered in an NSFW channel
// (MediaCover); a covered video isn't loaded.
// Images open in the image viewer with the message's other images, like people's; they stay
// links, so a middle or Ctrl click still opens one in a new tab.
export default function MessageFiles({ attachments, shownElsewhere = [] }) {
  const cover = useMediaCover();
  const viewer = useContext(ImageViewerContext);
  const reader = useContext(ReaderContext);
  const s3Endpoint = useContext(ConfigContext)?.s3Endpoint;
  const files = (attachments ?? []).filter((file) => !shownElsewhere.includes(file.url));
  if (!files.length) return null;
  return (
    <div className="message-files">
      {files.map((file) => {
        const type = file.content_type ?? '';
        if (type.startsWith('image/')) {
          return (
            <MediaCover key={file.id} label={cover} name={file.filename}>
              <a
                href={file.url}
                target="_blank"
                rel="noopener noreferrer"
                className="message-file-image"
                {...(viewer ? {
                  ref: galleryItemRef({ src: file.url, name: file.filename, size: file.size, width: file.width, height: file.height }),
                  'data-gallery-item': '',
                  onClick: (e) => {
                    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
                    e.preventDefault();
                    viewer.openImage(galleryAround(e.currentTarget));
                  },
                } : {})}
              >
                <img src={file.url} alt={file.description ?? file.filename} width={file.width} height={file.height} loading="lazy" />
              </a>
            </MediaCover>
          );
        }
        if (type.startsWith('video/')) {
          return (
            <MediaCover
              key={file.id}
              label={cover}
              name={file.filename}
              placeholder={<span className="attachment-media attachment-spoiler-blank" style={mediaBoxStyle(file.width, file.height)} />}
            >
              <VideoPlayer
                src={file.url}
                mediaKey={file.url}
                name={file.filename}
                size={file.size}
                width={file.width}
                height={file.height}
                onDownload={() => saveUrlAs(file.url, file.filename)}
              />
            </MediaCover>
          );
        }
        const box = (
          <a key={file.id} className="message-file-box" href={file.url} download={file.filename} target="_blank" rel="noopener noreferrer">
            <Icon icon={faFile} className="message-file-icon" />
            <span className="message-file-name">{file.filename}</span>
            <span className="vc-hint">{fileSize(file.size)}</span>
          </a>
        );
        if (playableAudioType(type, file.filename)) {
          return (
            <AudioPlayer
              key={file.id}
              load={async () => file.url}
              recover={async (failedSrc, code) => {
                if (code !== MEDIA_ERR_NETWORK && await canReach(failedSrc)) return null;
                throw new Error('Audio unreachable');
              }}
              name={file.filename}
              size={file.size}
              onDownload={() => saveUrlAs(file.url, file.filename)}
              fallback={box}
            />
          );
        }
        // A book or PDF in our own file store opens in its reader too (EPUB reader and PDF reader,
        // docs/uploads.md).
        const kind = isEpub(type, file.filename) ? 'epub' : isPdf(type, file.filename) ? 'pdf' : null;
        if (!reader || !kind || !inOwnStore(file.url, s3Endpoint)) return box;
        const read = () => reader.openReader({
          kind,
          name: file.filename,
          positionKey: positionKeyFor(file.url),
          load: async () => {
            const res = await fetch(file.url);
            if (!res.ok) throw new Error(`Download failed (${res.status})`);
            return res.blob();
          },
        });
        const label = kind === 'pdf' ? t('media.pdf.openName', { name: file.filename }) : t('media.epub.readName', { name: file.filename });
        return (
          <div key={file.id} className="message-file-book">
            {box}
            <button type="button" className="attachment-book-read" onClick={read} aria-label={label}>
              <Icon icon={faBookOpen} /> {kind === 'pdf' ? t('media.pdf.open') : t('media.epub.read')}
            </button>
          </div>
        );
      })}
    </div>
  );
}

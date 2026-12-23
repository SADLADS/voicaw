import React, { useContext } from 'react';
import { ImageViewerContext } from '../../contexts';
import { useAttachmentSrc } from '../../hooks/useAttachmentSrc';
import { galleryAround, galleryItemFromUrl, galleryItemRef } from '../../utils/imageGallery';
import { t } from '../../i18n';

// A document's cover image as a banner (cropped to its box): on feed cards, over the document
// and in the editor. Nothing without a cover; a soft placeholder while it decrypts. Its menu
// (copy, save...) opens by right-clicking it, or holding it on a phone (useImageHold). `viewable`
// (over the document): clicking it, or Enter, opens it in the image viewer, whole, with the
// document's other pictures; a feed card's click opens the document instead.
export default function DocumentCover({ cover, className = '', viewable = false }) {
  const viewer = useContext(ImageViewerContext);
  const { src, failed, external } = useAttachmentSrc(cover);
  if (!cover) return null;
  const name = t('documents.cover.imageName');
  const open = (e) => viewer.openImage(galleryAround(e.currentTarget));
  const viewProps = viewable && viewer ? {
    className: 'viewable',
    role: 'button',
    tabIndex: 0,
    onClick: open,
    onKeyDown: (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        open(e);
      }
    },
  } : {};
  return (
    <div className={`document-cover ${className}${src ? '' : ' loading'}`} aria-hidden={!src}>
      {src && !failed && (
        <img
          ref={galleryItemRef(galleryItemFromUrl(cover, name))}
          data-gallery-item=""
          src={src}
          alt={viewProps.role ? name : ''}
          draggable={false}
          referrerPolicy={external ? 'no-referrer' : undefined}
          {...viewProps}
        />
      )}
    </div>
  );
}

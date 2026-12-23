import React, { useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import '../../assets/css/guilds.css';
import '../../assets/css/voice.css';
import { DEFAULT_USER_VOLUME, maxUserVolume, setUserVolume, useUserVolume } from '../../voice/userVolumes';
import { placeMenu } from '../../utils/menuPlacement';
import { apiId } from '../../utils/copyId';
import { useBackClosesWhile } from '../../hooks/useBackCloses';
import { t } from '../../i18n';

// How loud one person is on this device (Discord's User Volume), 0–200% (100% where voices
// can't be boosted, userVolumes.js `maxUserVolume`): a slider floating by
// `anchor` (a rect) on a computer, a sheet from the bottom on a phone (`sheet`). Changes apply
// at once. Escape, or a click outside (Back, on a phone), closes it. Copy User ID beside Reset, as right-clicking
// someone elsewhere has it.
export default function UserVolumeMenu({ userId, name, anchor, sheet = false, onClose }) {
  const volume = useUserVolume(userId);
  // One saved above what this device can play shows (and plays) as the most it can.
  const percent = Math.round(Math.min(volume, maxUserVolume()) * 100);
  const sliderId = useId();
  const rootRef = useRef(null);
  // A click only counts from a touch that started on the sheet (not the finger lifting from the
  // long press that opened it).
  const touchedHere = useRef(false);
  const sliderRef = useRef(null);
  const [position, setPosition] = useState({ left: anchor?.left ?? 0, top: anchor?.bottom ?? 0, visibility: 'hidden' });

  useBackClosesWhile(sheet, onClose, 'voicawMenu');

  useLayoutEffect(() => {
    if (sheet || !anchor) return;
    setPosition(placeMenu(anchor, rootRef.current.getBoundingClientRect(), false));
  }, [anchor, sheet]);

  // On a computer the slider takes the focus, so arrow keys change it straight away.
  const placed = position.visibility !== 'hidden';
  useEffect(() => {
    if (!sheet && placed) sliderRef.current?.focus({ preventScroll: true });
  }, [sheet, placed]);

  useEffect(() => {
    const onKey = (e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener('keydown', onKey);
    if (sheet) return () => window.removeEventListener('keydown', onKey);
    const onDown = (e) => { if (!rootRef.current?.contains(e.target)) onClose(); };
    document.addEventListener('mousedown', onDown);
    document.addEventListener('touchstart', onDown);
    window.addEventListener('blur', onClose);
    window.addEventListener('resize', onClose);
    return () => {
      window.removeEventListener('keydown', onKey);
      document.removeEventListener('mousedown', onDown);
      document.removeEventListener('touchstart', onDown);
      window.removeEventListener('blur', onClose);
      window.removeEventListener('resize', onClose);
    };
  }, [sheet, onClose]);

  const body = (
    <>
      <div className="user-volume-head">
        <label htmlFor={sliderId}>{t('voice.userVolume.title')}</label>
        <span className="user-volume-value">{t('voice.userVolume.percent', { percent })}</span>
      </div>
      <input
        ref={sliderRef}
        id={sliderId}
        className="user-volume-slider"
        type="range"
        min={0}
        max={maxUserVolume() * 100}
        step={1}
        value={percent}
        aria-valuetext={t('voice.userVolume.percent', { percent })}
        onChange={(e) => setUserVolume(userId, Number(e.target.value) / 100)}
      />
      <div className="user-volume-actions">
        <button
          type="button"
          className="user-volume-reset"
          disabled={volume === DEFAULT_USER_VOLUME}
          onClick={() => setUserVolume(userId, DEFAULT_USER_VOLUME)}
        >
          {t('voice.userVolume.reset')}
        </button>
        <button
          type="button"
          className="user-volume-reset"
          onClick={() => {
            onClose();
            navigator.clipboard.writeText(apiId('user', userId));
          }}
        >
          {t('common.copyId.user')}
        </button>
      </div>
    </>
  );

  if (sheet) {
    return createPortal(
      <div
        className="action-sheet-backdrop"
        onPointerDown={() => { touchedHere.current = true; }}
        onClickCapture={(e) => {
          if (!touchedHere.current) {
            e.preventDefault();
            e.stopPropagation();
          }
        }}
        onClick={onClose}
        onContextMenu={(e) => e.preventDefault()}
      >
        <div
          className="action-sheet context-sheet user-volume-sheet"
          role="dialog"
          aria-label={t('voice.userVolume.dialogLabel', { name })}
          onClick={(e) => e.stopPropagation()}
        >
          <div className="context-sheet-title"><span>{name}</span></div>
          {body}
        </div>
      </div>,
      document.body
    );
  }

  return createPortal(
    <div
      ref={rootRef}
      className="guild-menu context-menu user-volume-menu"
      style={position}
      role="dialog"
      aria-label={t('voice.userVolume.dialogLabel', { name })}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="user-volume-name">{name}</div>
      {body}
    </div>,
    document.body
  );
}

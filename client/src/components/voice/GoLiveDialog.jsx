import React, { useEffect, useState } from 'react';
import Modal from '../guild/Modal';
import { useVoice } from '../../hooks/useVoice';
import { desktop } from '../../utils/desktop';
import { startScreenShare } from '../../voice/voiceClient';
import StreamQualityPicker from './StreamQualityPicker';
import { t } from '../../i18n';

// A browser's step before its own screen picker: the stream's quality, then Go Live (a click,
// which the browser needs to ask what to share). The desktop app's ScreenPicker has the same
// choices beside its screens, except on Wayland (desktop.systemPicker), where the system asks:
// then it's this dialog, with whether to share the sound (a browser asks that itself).
export default function GoLiveDialog({ onClose }) {
  const voice = useVoice();
  const systemPicker = Boolean(desktop?.systemPicker);
  const [sound, setSound] = useState(null); // { canShareSound, soundFrom }, once known
  const [audio, setAudio] = useState(true);

  useEffect(() => {
    if (!systemPicker) return undefined;
    let gone = false;
    desktop.getScreenSound().catch(() => null).then((result) => {
      if (!gone) setSound(result ?? { canShareSound: false, soundFrom: null });
    });
    return () => { gone = true; };
  }, [systemPicker]);

  const goLive = () => {
    onClose();
    if (systemPicker) startScreenShare({ audio: audio && sound.canShareSound, soundFrom: sound.soundFrom });
    else startScreenShare();
  };
  return (
    <Modal
      title={t('voice.screenPicker.title')}
      onClose={onClose}
      className="go-live-dialog"
      actions={(
        <>
          {sound?.canShareSound && (
            <label className="screen-picker-sound me-auto">
              <input type="checkbox" checked={audio} onChange={(e) => setAudio(e.target.checked)} />
              <span>{t('voice.screenPicker.shareSound')}</span>
            </label>
          )}
          <button type="button" className="btn btn-secondary btn-sm" onClick={onClose}>{t('common.cancel')}</button>
          <button type="button" className="btn btn-primary btn-sm vc-button" disabled={systemPicker && !sound} onClick={goLive}>
            {t('voice.screenPicker.goLive')}
          </button>
        </>
      )}
    >
      <StreamQualityPicker limit={voice.streamLimit} />
      <p className="vc-hint">{systemPicker ? t('voice.streamQuality.systemAsks') : t('voice.streamQuality.browserAsks')}</p>
    </Modal>
  );
}

import React from 'react';
import { Icon } from './Icon';
import { faDownload, faPause, faPlay, faSpinner } from '@fortawesome/free-solid-svg-icons';
import { waveformBars } from '../services/voiceMessage';
import { useAudioPlayer } from '../hooks/useAudioPlayer';
import { formatDuration } from '../utils/videoPlayer';
import { t } from '../i18n';
import '../assets/css/voiceMessages.css';

const BARS = 40;

// A voice message in a message (as Discord's): play/pause, its waveform (filled as it plays;
// click or drag on it to go there, ← → keys), the time, and the speed (1×, 1.5×, 2×).
// `src`: the file's URL if it's at hand (the sender's own), else `load()` resolves to one when
// Play is first pressed (an encrypted attachment is downloaded then). `duration` (seconds)
// and `waveform` (bytes) come from the attachment URL. `onDownload` saves the file.
export default function VoiceMessage({ src: givenSrc = null, load, duration: givenDuration, waveform, name, onDownload }) {
  const {
    status, paused, time, duration, rate, played, toggle, nextRate, seekProps, audioRef, audioProps,
  } = useAudioPlayer({ src: givenSrc, load, duration: givenDuration });
  const bars = waveformBars(waveform, BARS);

  const shownTime = !paused || time > 0 ? time : duration;
  const loading = status === 'loading';

  return (
    // A span: markdown puts images (attachments) inside <p>.
    <span className={`voice-message${paused ? '' : ' playing'}${status === 'error' ? ' failed' : ''}`}>
      <button
        type="button"
        className="voice-message-play"
        onClick={toggle}
        disabled={loading}
        aria-label={paused ? t('media.voice.play') : t('media.voice.pause')}
        title={paused ? t('media.voice.play') : t('media.voice.pause')}
      >
        <Icon icon={loading ? faSpinner : paused ? faPlay : faPause} spin={loading} fixedWidth />
      </button>
      <span
        className="voice-message-wave"
        role="slider"
        tabIndex={0}
        aria-label={t('media.voice.seek')}
        aria-valuemin={0}
        aria-valuemax={Math.round(duration)}
        aria-valuenow={Math.round(time)}
        aria-valuetext={t('media.video.timeOf', { time: formatDuration(time), duration: formatDuration(duration) })}
        {...seekProps}
      >
        {bars.map((height, i) => (
          <span
            key={i}
            className={`voice-message-bar${(i + 0.5) / BARS <= played ? ' played' : ''}`}
            style={{ height: `${Math.max(12, Math.round(height * 100))}%` }}
          />
        ))}
      </span>
      <span className="voice-message-time">
        {status === 'error' ? t('media.voice.failed') : formatDuration(shownTime)}
      </span>
      <button
        type="button"
        className="voice-message-rate"
        onClick={nextRate}
        aria-label={t('media.voice.speed', { rate })}
        title={t('media.voice.speedTitle')}
      >
        {t('media.voice.rate', { rate })}
      </button>
      {onDownload && (
        <button
          type="button"
          className="voice-message-download"
          onClick={() => onDownload()}
          aria-label={t('media.attachment.download', { name })}
          title={t('media.attachment.download', { name })}
        >
          <Icon icon={faDownload} />
        </button>
      )}
      <audio ref={audioRef} {...audioProps} />
    </span>
  );
}

import React, { useEffect, useState } from 'react';
import { Icon } from './Icon';
import {
  faDownload, faPause, faPlay, faSpinner, faVolumeHigh, faVolumeLow, faVolumeXmark,
} from '@fortawesome/free-solid-svg-icons';
import { useAudioPlayer } from '../hooks/useAudioPlayer';
import { formatBytes } from '../utils/formatBytes';
import { formatDuration, readVideoPrefs, setVideoVolume, toggleVideoMute } from '../utils/videoPlayer';
import { t } from '../i18n';
import '../assets/css/audioPlayer.css';

// A sound sent as a file (docs/uploads.md, Audio files): its name and size, play/pause, a seek
// bar, the time, speed, volume (the videos', kept per device; not on phones, which have buttons
// for it) and download. `src`, `load`, `recover`, `release` and `duration` are useAudioPlayer's;
// `onDownload(onProgress)` saves the file. `fallback` takes its place once the browser turns out
// not to play the file.
export default function AudioPlayer({ src, load, recover, release, duration: givenDuration, name, size, onDownload, fallback }) {
  const [unplayable, setUnplayable] = useState(false);
  const [saving, setSaving] = useState(null); // null, how far (0 to 1), or 'failed'
  const [volume, setVolume] = useState(() => {
    const prefs = readVideoPrefs();
    return prefs.muted ? 0 : prefs.volume;
  });
  const {
    src: playerSrc, status, progress, paused, time, duration, rate, played, toggle, nextRate, seekProps, audioRef, audioProps,
  } = useAudioPlayer({ src, load, recover, release, duration: givenDuration, onUnplayable: () => setUnplayable(true) });

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) return;
    const prefs = readVideoPrefs();
    audio.volume = prefs.volume;
    audio.muted = prefs.muted;
  }, [audioRef, playerSrc]);

  if (unplayable) return fallback;

  const save = async () => {
    setSaving(0);
    try {
      await onDownload(setSaving);
      setSaving(null);
    } catch (err) {
      console.error('Failed to download audio', err);
      setSaving('failed');
    }
  };

  const loading = status === 'loading';
  const busy = typeof saving === 'number';
  const downloaded = busy ? saving : loading ? progress : null;
  let detail = formatBytes(size);
  if (downloaded > 0 && downloaded < 1) detail = t('media.attachment.downloading', { percent: Math.floor(downloaded * 100) });
  else if (saving === 'failed') detail = t('media.attachment.downloadFailed');
  else if (status === 'error') detail = t('media.voice.failed');
  const failed = !busy && !loading && (saving === 'failed' || status === 'error');
  const playLabel = paused ? t('media.audio.play', { name }) : t('media.audio.pause', { name });
  const muteLabel = volume === 0 ? t('common.unmute') : t('common.mute');

  return (
    // Spans: markdown puts images (attachments) inside <p>.
    <span className={`audio-player${failed ? ' failed' : ''}`}>
      <span className="audio-player-row">
        <button type="button" className="audio-player-play" onClick={toggle} disabled={loading} aria-label={playLabel} title={playLabel}>
          <Icon icon={loading ? faSpinner : paused ? faPlay : faPause} spin={loading} fixedWidth />
        </button>
        <span className="audio-player-info">
          <span className="audio-player-name" title={name}>{name}</span>
          <span className="audio-player-detail">{detail}</span>
        </span>
        <button
          type="button"
          className="audio-player-button"
          onClick={save}
          disabled={busy}
          aria-label={t('media.attachment.download', { name })}
          title={t('media.attachment.download', { name })}
        >
          <Icon icon={faDownload} />
        </button>
      </span>
      <span className="audio-player-row">
        <span
          className="audio-player-seek"
          role="slider"
          tabIndex={0}
          aria-label={t('media.audio.seek', { name })}
          aria-valuemin={0}
          aria-valuemax={Math.round(duration)}
          aria-valuenow={Math.round(time)}
          aria-valuetext={t('media.video.timeOf', { time: formatDuration(time), duration: formatDuration(duration) })}
          {...seekProps}
        >
          <span className="audio-player-track">
            <span className="audio-player-played" style={{ width: `${played * 100}%` }} />
            <span className="audio-player-thumb" style={{ left: `${played * 100}%` }} />
          </span>
        </span>
        <span className="audio-player-time">
          {duration > 0 ? `${formatDuration(time)} / ${formatDuration(duration)}` : formatDuration(time)}
        </span>
        <button
          type="button"
          className="audio-player-button audio-player-rate"
          onClick={nextRate}
          aria-label={t('media.voice.speed', { rate })}
          title={t('media.voice.speedTitle')}
        >
          {t('media.voice.rate', { rate })}
        </button>
        <span className="audio-player-volume">
          <button type="button" className="audio-player-button" onClick={() => toggleVideoMute(audioRef.current)} aria-label={muteLabel} title={muteLabel}>
            <Icon icon={volume === 0 ? faVolumeXmark : volume < 0.5 ? faVolumeLow : faVolumeHigh} fixedWidth />
          </button>
          <input
            type="range"
            min={0}
            max={1}
            step={0.05}
            value={volume}
            onChange={(e) => setVideoVolume(audioRef.current, Number(e.target.value))}
            aria-label={t('media.video.volume')}
          />
        </span>
      </span>
      <audio
        ref={audioRef}
        {...audioProps}
        onVolumeChange={(e) => setVolume(e.currentTarget.muted ? 0 : e.currentTarget.volume)}
      />
    </span>
  );
}

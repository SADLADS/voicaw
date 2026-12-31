import { useEffect, useRef, useState } from 'react';
import { findDuration } from '../services/voiceMessage';
import { pinObjectUrl, unpinObjectUrl } from '../services/attachmentCache';

const RATES = [1, 1.5, 2];
const SEEK_STEP = 5; // seconds, for the arrow keys
// The voice message or sound playing, so starting another pauses it.
let playing = null;

// Playing one <audio>: a voice message's (VoiceMessage.jsx) or an audio file's (AudioPlayer.jsx).
// Give `audioProps` to the <audio> and `seekProps` to the slider under it.
// - `src`: the file's URL if it's at hand, else `load(onProgress)` resolves to one when Play is
//   first pressed. `duration` (seconds) if it's known before.
// - `recover(failedSrc, code, onProgress)`, once a URL failed: resolves to another to carry on
//   with, or null when the browser can't play the file, which `onUnplayable` then hears.
//   When it throws, the status is 'error' and Play tries again; without it, a failure means
//   `onUnplayable` too, or 'error' without that either.
// - `release(src)`: a URL `load` or `recover` gave isn't used any more.
export function useAudioPlayer({ src: givenSrc = null, load, recover, release, onUnplayable, duration: givenDuration }) {
  const audioRef = useRef(null);
  const [src, setSrc] = useState(givenSrc);
  const [status, setStatus] = useState('idle'); // 'loading', 'error'
  const [progress, setProgress] = useState(null); // of a whole download, 0 to 1
  const [paused, setPaused] = useState(true);
  const [time, setTime] = useState(0);
  const [rate, setRate] = useState(1);
  const [duration, setDuration] = useState(givenDuration || 0);
  const [seekable, setSeekable] = useState(false);
  const playWhenReady = useRef(false);
  const seekTo = useRef(null);
  const wanted = useRef(false); // it was playing, or asked to
  const live = useRef(true);
  // While findDuration is reading to the end: its times aren't where it's playing.
  const measuring = useRef(false);
  const dragging = useRef(false);
  const releaseRef = useRef(release);
  releaseRef.current = release;

  useEffect(() => {
    live.current = true;
    const audio = audioRef.current;
    return () => {
      live.current = false;
      if (playing === audio) playing = null;
    };
  }, []);

  // A decrypted copy in use isn't let go of by the cache.
  useEffect(() => {
    if (!src) return undefined;
    pinObjectUrl(src);
    return () => {
      unpinObjectUrl(src);
      releaseRef.current?.(src);
    };
  }, [src]);

  // Gets a URL from `getting(onProgress)` and plays it once it's loaded.
  async function playFrom(getting) {
    setStatus('loading');
    setProgress(null);
    try {
      const url = await getting((fraction) => live.current && setProgress(fraction));
      if (!live.current) {
        if (url) releaseRef.current?.(url);
        return;
      }
      if (!url) {
        onUnplayable?.();
        return;
      }
      playWhenReady.current = wanted.current;
      setSrc(url);
      setStatus('idle');
    } catch (err) {
      console.error('Failed to load audio', err);
      if (live.current) setStatus('error');
    }
  }

  function play() {
    const audio = audioRef.current;
    if (!audio || status === 'loading') return;
    wanted.current = true;
    if (!src) {
      if (load) playFrom(load);
      return;
    }
    Promise.resolve(audio.play()).catch((err) => {
      // Paused again before it began, a file that can't play (onError hears that), or a
      // browser that wants a fresh tap: the play button stays.
      if (['AbortError', 'NotSupportedError', 'NotAllowedError'].includes(err?.name)) return;
      console.error('Failed to play audio', err);
      setStatus('error');
    });
  }

  function toggle() {
    if (audioRef.current?.paused) {
      play();
    } else {
      audioRef.current?.pause();
    }
  }

  // The file loaded: find its length (a recording may not say), then play if asked to.
  async function onLoadedMetadata() {
    const audio = audioRef.current;
    measuring.current = true;
    const found = await findDuration(audio);
    measuring.current = false;
    if (Number.isFinite(found) && found > 0) setDuration(found);
    setSeekable(true);
    audio.playbackRate = rate;
    if (seekTo.current != null) {
      audio.currentTime = seekTo.current;
      seekTo.current = null;
    }
    if (playWhenReady.current) {
      playWhenReady.current = false;
      play();
    }
  }

  function onError() {
    if (!src) return;
    const failedSrc = src;
    const code = audioRef.current?.error?.code;
    setPaused(true);
    setSeekable(false);
    measuring.current = false;
    // A copy that's all here can be looked into unasked; anything else would be downloaded.
    if (recover && (wanted.current || failedSrc.startsWith('blob:'))) {
      if (seekTo.current == null && time > 0) seekTo.current = time;
      // Without a URL meanwhile, so that Play after another failure starts afresh.
      setSrc(null);
      playFrom((onProgress) => recover(failedSrc, code, onProgress));
      return;
    }
    if (!recover && onUnplayable) {
      onUnplayable();
      return;
    }
    if (load) setSrc(null);
    setStatus('error');
  }

  function nextRate() {
    const next = RATES[(RATES.indexOf(rate) + 1) % RATES.length];
    setRate(next);
    if (audioRef.current) audioRef.current.playbackRate = next;
  }

  // Goes to `fraction` of the way through (before it's loaded: once it is, and it plays).
  function seek(fraction) {
    const audio = audioRef.current;
    // Its length isn't known until it's loaded: only start it.
    if (!(duration > 0)) {
      play();
      return;
    }
    const to = Math.min(Math.max(0, fraction), 1) * duration;
    setTime(to);
    if (audio && seekable) {
      audio.currentTime = to;
    } else {
      seekTo.current = to;
      play();
    }
  }

  const fractionAt = (e) => {
    const rect = e.currentTarget.getBoundingClientRect();
    return rect.width > 0 ? (e.clientX - rect.left) / rect.width : 0;
  };
  const stopDragging = () => {
    dragging.current = false;
  };

  return {
    src,
    status,
    progress,
    paused,
    time,
    duration,
    rate,
    played: duration > 0 ? Math.min(1, time / duration) : 0,
    toggle,
    nextRate,
    seekProps: {
      onPointerDown: (e) => {
        if (e.button !== 0) return;
        dragging.current = true;
        e.currentTarget.setPointerCapture?.(e.pointerId);
        seek(fractionAt(e));
      },
      onPointerMove: (e) => {
        if (dragging.current && seekable) seek(fractionAt(e));
      },
      onPointerUp: stopDragging,
      onPointerCancel: stopDragging,
      onKeyDown: (e) => {
        if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
        e.preventDefault();
        const step = e.key === 'ArrowRight' ? SEEK_STEP : -SEEK_STEP;
        if (duration > 0) seek((time + step) / duration);
      },
    },
    audioRef,
    audioProps: {
      src: src ?? undefined,
      preload: src ? 'metadata' : 'none',
      onLoadedMetadata,
      onPlay: () => {
        if (playing && playing !== audioRef.current) playing.pause();
        playing = audioRef.current;
        setStatus('idle');
        setPaused(false);
      },
      onPause: () => {
        wanted.current = false;
        setPaused(true);
      },
      onEnded: () => {
        setPaused(true);
        setTime(0);
        if (audioRef.current) audioRef.current.currentTime = 0;
      },
      onTimeUpdate: (e) => {
        if (!dragging.current && !measuring.current && Number.isFinite(e.currentTarget.currentTime)) setTime(e.currentTarget.currentTime);
      },
      onError,
    },
  };
}

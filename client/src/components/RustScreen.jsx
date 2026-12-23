import React, { useEffect, useRef, useState } from 'react';
import { useDateFormat } from '../utils/dateFormat';
import { t } from '../i18n';

// Shows a screen written in Rust (client/screens, see Rust screens in docs/client.md): `show` is
// its function there ('showDevices'). The WebAssembly is loaded when the first one is shown.
export default function RustScreen({ show }) {
  const element = useRef(null);
  const screen = useRef(null);
  // 'loading', 'shown' or 'failed'.
  const [state, setState] = useState('loading');
  const dateFormat = useDateFormat();

  useEffect(() => {
    let cancelled = false;
    import('../screens')
      .then(({ default: screens }) => {
        if (cancelled) return;
        screen.current = screens[show](element.current);
        setState('shown');
      })
      .catch((err) => {
        // Not the error's own words: a crash in WebAssembly only says "unreachable".
        console.error(`Could not show ${show}`, err);
        if (!cancelled) setState('failed');
      });
    return () => {
      cancelled = true;
      screen.current?.free();
      screen.current = null;
    };
  }, [show]);

  useEffect(() => { screen.current?.datesChanged(); }, [dateFormat]);

  return (
    <>
      {state !== 'shown' && (
        <div className="settings-card">
          {state === 'loading'
            ? <p className="admin-setting-help">{t('common.loading')}</p>
            : <p className="error-msg" role="alert">{t('errors.text.unknown')}</p>}
        </div>
      )}
      <div ref={element} />
    </>
  );
}

import React, { useState } from 'react';
import { setPreference, usePreferences } from '../utils/preferences';
import { t } from '../i18n';
import { errorText } from '../utils/errors';

const MINUTES = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

// Settings → Notifications: how long after you last used your computer your phone gets
// notifications again (server/phonePushes.js). Saved to your account.
export default function PhoneNotificationSettings() {
  const { phonePushMinutes } = usePreferences();
  const [error, setError] = useState(null);
  const change = (e) => {
    setError(null);
    setPreference('phonePushMinutes', Number(e.target.value)).catch((err) => setError(errorText(err, t('settings.savingFailed'))));
  };
  return (
    <div className="settings-card">
      <h5>{t('settings.phoneNotifications.title')}</h5>
      <div className="phone-notification-settings">
        <label htmlFor="phone-push-minutes">{t('settings.phoneNotifications.label')}</label>
        <select id="phone-push-minutes" value={phonePushMinutes} onChange={change}>
          {MINUTES.map((count) => <option key={count} value={count}>{t('settings.phoneNotifications.minutes', { count })}</option>)}
        </select>
      </div>
      <p className="vc-hint">{t('settings.phoneNotifications.hint')}</p>
      {error && <p className="error-msg" role="alert">{error}</p>}
    </div>
  );
}

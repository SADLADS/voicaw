// The screens written in Rust (client/screens, see Rust screens in docs/client.md): loads their
// WebAssembly and lends them the app's own API client, translations, dates, errors and icons
// (screens/src/host.rs). Import it when a screen is shown, not before (components/RustScreen.jsx).
import { faDesktop, faLaptop, faMobileScreenButton } from '@fortawesome/free-solid-svg-icons';
import init, * as screens from '../../screens/pkg/voicaw_screens.js';
import wasmUrl from '../../screens/pkg/voicaw_screens_bg.wasm?url';
import { wasmSource } from '../core/wasmSource';
import { t } from '../i18n';
import api from '../utils/api';
import { formatDate, formatDateTime } from '../utils/dateFormat';
import { errorText } from '../utils/errors';

const ICONS = Object.fromEntries([faDesktop, faLaptop, faMobileScreenButton].map(({ iconName, icon }) => (
  [iconName, { width: icon[0], height: icon[1], path: icon[4] }]
)));

await init({ module_or_path: await wasmSource(wasmUrl, 'screens/pkg/voicaw_screens_bg.wasm') });

screens.setHost({
  request: async (method, path) => (await api[method](path)).data,
  t: (key, values) => t(key, values),
  errorText: (error, fallback) => errorText(error, fallback),
  formatDate,
  formatDateTime,
  icon: (name) => ICONS[name],
});

export default screens;

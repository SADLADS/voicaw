import React from 'react';
import RustScreen from './RustScreen';

// Settings → Devices, written in Rust: client/screens/src/devices.rs.
export default function DeviceSettings() {
  return <RustScreen show="showDevices" />;
}

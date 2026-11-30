'use strict';
// macOS: the system libraries Electron's own framework links, for the native addons that count on them.
//
// A native addon built for Electron may leave a symbol to be found in the process (the flat namespace: `-undefined
// dynamic_lookup`) instead of linking the framework that has it. In Electron the symbol is there: Electron Framework
// links some sixty system frameworks and libraries, loaded with it before any addon. A Node links none of them, and
// such an addon fails to load: Bitwarden's desktop-napi did, "symbol not found in flat namespace
// '_OBJC_CLASS_$_ASCredentialIdentityStore'" (AuthenticationServices), and took the app down with it.
//
// On macOS, process.dlopen (which `require` of a .node file uses) loads an addon that fails so again, once those
// libraries are loaded. An app with no such addon never loads them (they cost some 60 ms, and 2 MB of physical
// footprint: they are the system's, mapped from its shared cache already). A first try binds every symbol at once
// (RTLD_NOW), so that one left to the flat namespace fails there, not at its first call; one that dyld refuses
// otherwise is tried again as it was asked, and an error from the addon's own start stands as it is.
//
// A system library is loaded through process.dlopen too, which then throws ("did not self-register": it is no addon);
// it stays loaded nonetheless, as every library of the shared cache does once loaded (dyld never unloads them).
//
// The list: the union of Electron Framework's system load commands (arm64, `otool -L`) in Electron 39.2, 44.10 and 45.3.

const os = require('node:os');

const LIBRARIES = [
  '/System/Library/Frameworks/AVFAudio.framework/Versions/A/AVFAudio',
  '/System/Library/Frameworks/AVFoundation.framework/Versions/A/AVFoundation',
  '/System/Library/Frameworks/Accelerate.framework/Versions/A/Accelerate',
  '/System/Library/Frameworks/Accessibility.framework/Versions/A/Accessibility',
  '/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit',
  '/System/Library/Frameworks/ApplicationServices.framework/Versions/A/ApplicationServices',
  '/System/Library/Frameworks/AudioToolbox.framework/Versions/A/AudioToolbox',
  '/System/Library/Frameworks/AudioUnit.framework/Versions/A/AudioUnit',
  '/System/Library/Frameworks/AuthenticationServices.framework/Versions/A/AuthenticationServices',
  '/System/Library/Frameworks/CFNetwork.framework/Versions/A/CFNetwork',
  '/System/Library/Frameworks/Carbon.framework/Versions/A/Carbon',
  '/System/Library/Frameworks/Cocoa.framework/Versions/A/Cocoa',
  '/System/Library/Frameworks/CoreAudio.framework/Versions/A/CoreAudio',
  '/System/Library/Frameworks/CoreBluetooth.framework/Versions/A/CoreBluetooth',
  '/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation',
  '/System/Library/Frameworks/CoreGraphics.framework/Versions/A/CoreGraphics',
  '/System/Library/Frameworks/CoreHaptics.framework/Versions/A/CoreHaptics',
  '/System/Library/Frameworks/CoreImage.framework/Versions/A/CoreImage',
  '/System/Library/Frameworks/CoreLocation.framework/Versions/A/CoreLocation',
  '/System/Library/Frameworks/CoreMIDI.framework/Versions/A/CoreMIDI',
  '/System/Library/Frameworks/CoreML.framework/Versions/A/CoreML',
  '/System/Library/Frameworks/CoreMedia.framework/Versions/A/CoreMedia',
  '/System/Library/Frameworks/CoreMediaIO.framework/Versions/A/CoreMediaIO',
  '/System/Library/Frameworks/CoreServices.framework/Versions/A/CoreServices',
  '/System/Library/Frameworks/CoreText.framework/Versions/A/CoreText',
  '/System/Library/Frameworks/CoreVideo.framework/Versions/A/CoreVideo',
  '/System/Library/Frameworks/CoreWLAN.framework/Versions/A/CoreWLAN',
  '/System/Library/Frameworks/CryptoTokenKit.framework/Versions/A/CryptoTokenKit',
  '/System/Library/Frameworks/DiskArbitration.framework/Versions/A/DiskArbitration',
  '/System/Library/Frameworks/ForceFeedback.framework/Versions/A/ForceFeedback',
  '/System/Library/Frameworks/Foundation.framework/Versions/C/Foundation',
  '/System/Library/Frameworks/GameController.framework/Versions/A/GameController',
  '/System/Library/Frameworks/IOBluetooth.framework/Versions/A/IOBluetooth',
  '/System/Library/Frameworks/IOKit.framework/Versions/A/IOKit',
  '/System/Library/Frameworks/IOSurface.framework/Versions/A/IOSurface',
  '/System/Library/Frameworks/ImageCaptureCore.framework/Versions/A/ImageCaptureCore',
  '/System/Library/Frameworks/LocalAuthentication.framework/Versions/A/LocalAuthentication',
  '/System/Library/Frameworks/MediaAccessibility.framework/Versions/A/MediaAccessibility',
  '/System/Library/Frameworks/MediaPlayer.framework/Versions/A/MediaPlayer',
  '/System/Library/Frameworks/Metal.framework/Versions/A/Metal',
  '/System/Library/Frameworks/MetalKit.framework/Versions/A/MetalKit',
  '/System/Library/Frameworks/Network.framework/Versions/A/Network',
  '/System/Library/Frameworks/OpenDirectory.framework/Versions/A/OpenDirectory',
  '/System/Library/Frameworks/OpenGL.framework/Versions/A/OpenGL',
  '/System/Library/Frameworks/Quartz.framework/Versions/A/Quartz',
  '/System/Library/Frameworks/QuartzCore.framework/Versions/A/QuartzCore',
  '/System/Library/Frameworks/QuickLookThumbnailing.framework/Versions/A/QuickLookThumbnailing',
  '/System/Library/Frameworks/QuickLookUI.framework/Versions/A/QuickLookUI',
  '/System/Library/Frameworks/ScreenCaptureKit.framework/Versions/A/ScreenCaptureKit',
  '/System/Library/Frameworks/Security.framework/Versions/A/Security',
  '/System/Library/Frameworks/SecurityInterface.framework/Versions/A/SecurityInterface',
  '/System/Library/Frameworks/ServiceManagement.framework/Versions/A/ServiceManagement',
  '/System/Library/Frameworks/StoreKit.framework/Versions/A/StoreKit',
  '/System/Library/Frameworks/SystemConfiguration.framework/Versions/A/SystemConfiguration',
  '/System/Library/Frameworks/UniformTypeIdentifiers.framework/Versions/A/UniformTypeIdentifiers',
  '/System/Library/Frameworks/UserNotifications.framework/Versions/A/UserNotifications',
  '/System/Library/Frameworks/VideoToolbox.framework/Versions/A/VideoToolbox',
  '/System/Library/Frameworks/Vision.framework/Versions/A/Vision',
  '/System/Library/PrivateFrameworks/SkyLight.framework/Versions/A/SkyLight',
  '/usr/lib/libSystem.B.dylib',
  '/usr/lib/libbsm.0.dylib',
  '/usr/lib/libcups.2.dylib',
  '/usr/lib/libobjc.A.dylib',
  '/usr/lib/libpmenergy.dylib',
  '/usr/lib/libpmsample.dylib',
  '/usr/lib/libresolv.9.dylib',
  '/usr/lib/libsandbox.1.dylib',
];

const FLAT_NAMESPACE = /symbol not found in flat namespace/;
const INSTALLED = Symbol.for('unbound-electron.macos-libraries');

/**
 * `target.dlopen` (process's) made to load Electron's system libraries before an addon that fails for a symbol left
 * to the flat namespace, once, and to load that addon again. Returns what it did: { loaded() } (have the libraries been
 * loaded), or null where it does nothing (not macOS).
 */
function install({ target = process, platform = process.platform, libraries = LIBRARIES } = {}) {
  if (platform !== 'darwin' || typeof target.dlopen !== 'function') return null;
  if (target.dlopen[INSTALLED]) return target.dlopen[INSTALLED];
  const original = target.dlopen;
  const { RTLD_LAZY = 1, RTLD_NOW = 2 } = os.constants.dlopen || {};
  let loaded = false;
  const state = { loaded: () => loaded };
  const loadLibraries = () => {
    loaded = true;
    for (const file of libraries) {
      try {
        original.call(target, { exports: {} }, file);
      } catch {}
    }
  };
  const dlopen = function dlopen(module, filename, flags) {
    const asked = arguments.length > 2 ? [module, filename, flags] : [module, filename];
    if (loaded) return original.apply(this, asked);
    try {
      return original.call(this, module, filename, ((flags === undefined ? RTLD_LAZY : flags) & ~RTLD_LAZY) | RTLD_NOW);
    } catch (e) {
      // (An error that is not dyld's, "dlopen(…): …", came once the addon was loaded, from its start: it stands.)
      const message = String(e && e.message);
      if (!message.startsWith('dlopen(')) throw e;
      if (FLAT_NAMESPACE.test(message)) loadLibraries();
      return original.apply(this, asked);
    }
  };
  dlopen[INSTALLED] = state;
  target.dlopen = dlopen;
  return state;
}

module.exports = { LIBRARIES, install };

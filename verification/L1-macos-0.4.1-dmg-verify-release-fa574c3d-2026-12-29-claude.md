# L1 macOS 0.4.1 DMG checks (verify-release.sh)

- **Date:** 2026-12-29
- **Who:** Claude, from the maintainer's DMGs
- **Commit:** fa574c3d (the code the DMGs were built from, as stated by the maintainer)
- **Verdict:** PARTIAL: no Intel Mac hardware run; the Intel DMG was checked by these scripts only

## CaptureMann-0.4.1-arm64.dmg

SHA-256: 8bac3c7b379c9057a16c4c1032ee12b855feeb8a7c39adec9a005bd5681983d6

```text
== DMG target/bundle/CaptureMann-0.4.1-arm64.dmg
  ok       the DMG is signed and the signature verifies
  ok       stapler validate (DMG): ticket present
  ok       Gatekeeper accepts the DMG: target/bundle/CaptureMann-0.4.1-arm64.dmg: accepted
source=Notarized Developer ID
  ok       mounted read-only at /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cmverify.gMI9AY
  ok       Applications symlink present
== signature
  ok       codesign --verify --deep --strict
  identity: kind=devid authority='Developer ID Application: TRUNG TRAN (DJ2ALRFN66)' team='DJ2ALRFN66'
  designated requirement:
    identifier "dev.capturemann.app" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = DJ2ALRFN66
  ok       signed with a Developer ID Application certificate
== hardened runtime and timestamp (bundle)
  ok       bundle: hardened runtime (0x10000(runtime))
  ok       bundle: secure timestamp
== entitlements
  main executable entitlements: com.apple.security.device.audio-input com.apple.security.device.camera 
  ok       no get-task-allow
  ok       entitlements equal packaging/macos/CaptureMann.entitlements
  ok       the bundle seal carries the same entitlements
== Mach-O files under Contents
  ok       Contents/MacOS/capturemann: same identity
  ok       Contents/MacOS/capturemann: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/capturemann: secure timestamp
  ok       Contents/MacOS/cm-desktop: same identity
  ok       Contents/MacOS/cm-desktop: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-desktop: secure timestamp
  ok       Contents/MacOS/cm-mcp: same identity
  ok       Contents/MacOS/cm-mcp: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-mcp: secure timestamp
  ok       Contents/MacOS/cm-overlay: same identity
  ok       Contents/MacOS/cm-overlay: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-overlay: secure timestamp
  ok       Contents/MacOS/ffmpeg: same identity
  ok       Contents/MacOS/ffmpeg: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/ffmpeg: secure timestamp
  ok       Contents/MacOS/ffprobe: same identity
  ok       Contents/MacOS/ffprobe: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/ffprobe: secure timestamp
  ok       Contents/MacOS/llama-server: same identity
  ok       Contents/MacOS/llama-server: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/llama-server: secure timestamp
  ok       7 Mach-O files checked (identity, hardened runtime, timestamp, arm64 only)
  ok       no file or folder named for x86_64 inside the app
== Gatekeeper and notarization ticket
  ok       Gatekeeper: /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cmverify.gMI9AY/CaptureMann.app: accepted
source=Notarized Developer ID
  ok       the ticket is stapled to the DMG (the app inside carries none, which is normal)
== FFmpeg
  ok       bundled ffmpeg is an LGPL build (no gpl, nonfree, libx264, libx265, libfdk-aac)
  ok       ffprobe bundled
  ok       FFmpeg SOURCE-OFFER.txt and LICENSES present
== llama-server
  ok       bundled llama-server links no curl or OpenSSL
  ok       llama.cpp licence present
== speaker models
  ok       pyannote-segmentation-3-0.onnx matches its pinned SHA-256
  ok       campplus-sv-zh-en-16k-advanced.onnx matches its pinned SHA-256
  ok       dpdfnet2.onnx matches its pinned SHA-256
  ok       speaker model notice pyannote-segmentation-3.0-LICENSE.txt
  ok       speaker model notice campplus-3D-Speaker-NOTICE.txt
  ok       speaker model notice dpdfnet2-NOTICE.txt
== licences, version, platform
  ok       Resources/LICENSE
  ok       Resources/NOTICE
  ok       Resources/THIRD_PARTY_LICENSES.md
  ok       Info.plist version 0.4.1 equals the workspace version
  ok       LSMinimumSystemVersion 13.0
  ok       binary deployment targets checked with vtool (all <= 13.0 unless reported above)

result: passed, 0 warning(s)
```

## CaptureMann-0.4.1-x86_64.dmg

SHA-256: e21af4535d25e8919cc365ebf3e526bedb05ea001e6276446342c2e94874b99c

```text
== DMG target/bundle-x86_64/CaptureMann-0.4.1-x86_64.dmg
  ok       the DMG is signed and the signature verifies
  ok       stapler validate (DMG): ticket present
  ok       Gatekeeper accepts the DMG: target/bundle-x86_64/CaptureMann-0.4.1-x86_64.dmg: accepted
source=Notarized Developer ID
  ok       mounted read-only at /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cmverify.wHmHrA
  ok       Applications symlink present
== signature
  ok       codesign --verify --deep --strict
  identity: kind=devid authority='Developer ID Application: TRUNG TRAN (DJ2ALRFN66)' team='DJ2ALRFN66'
  designated requirement:
    identifier "dev.capturemann.app" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = DJ2ALRFN66
  ok       signed with a Developer ID Application certificate
== hardened runtime and timestamp (bundle)
  ok       bundle: hardened runtime (0x10000(runtime))
  ok       bundle: secure timestamp
== entitlements
  main executable entitlements: com.apple.security.device.audio-input com.apple.security.device.camera 
  ok       no get-task-allow
  ok       entitlements equal packaging/macos/CaptureMann.entitlements
  ok       the bundle seal carries the same entitlements
== Mach-O files under Contents
  ok       Contents/MacOS/capturemann: same identity
  ok       Contents/MacOS/capturemann: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/capturemann: secure timestamp
  ok       Contents/MacOS/cm-desktop: same identity
  ok       Contents/MacOS/cm-desktop: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-desktop: secure timestamp
  ok       Contents/MacOS/cm-mcp: same identity
  ok       Contents/MacOS/cm-mcp: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-mcp: secure timestamp
  ok       Contents/MacOS/cm-overlay: same identity
  ok       Contents/MacOS/cm-overlay: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/cm-overlay: secure timestamp
  ok       Contents/MacOS/ffmpeg: same identity
  ok       Contents/MacOS/ffmpeg: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/ffmpeg: secure timestamp
  ok       Contents/MacOS/ffprobe: same identity
  ok       Contents/MacOS/ffprobe: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/ffprobe: secure timestamp
  ok       Contents/MacOS/llama-server: same identity
  ok       Contents/MacOS/llama-server: hardened runtime (0x10000(runtime))
  ok       Contents/MacOS/llama-server: secure timestamp
  ok       7 Mach-O files checked (identity, hardened runtime, timestamp, x86_64 only)
  ok       no file or folder named for arm64 inside the app
== Gatekeeper and notarization ticket
  ok       Gatekeeper: /var/folders/xm/d48xc26519j40jmsdcwh6v040000gp/T//cmverify.wHmHrA/CaptureMann.app: accepted
source=Notarized Developer ID
  ok       the ticket is stapled to the DMG (the app inside carries none, which is normal)
== FFmpeg
  ok       bundled ffmpeg is an LGPL build (no gpl, nonfree, libx264, libx265, libfdk-aac)
  ok       ffprobe bundled
  ok       FFmpeg SOURCE-OFFER.txt and LICENSES present
== llama-server
  ok       bundled llama-server links no curl or OpenSSL
  ok       llama.cpp licence present
== speaker models
  ok       pyannote-segmentation-3-0.onnx matches its pinned SHA-256
  ok       campplus-sv-zh-en-16k-advanced.onnx matches its pinned SHA-256
  ok       dpdfnet2.onnx matches its pinned SHA-256
  ok       speaker model notice pyannote-segmentation-3.0-LICENSE.txt
  ok       speaker model notice campplus-3D-Speaker-NOTICE.txt
  ok       speaker model notice dpdfnet2-NOTICE.txt
== licences, version, platform
  ok       Resources/LICENSE
  ok       Resources/NOTICE
  ok       Resources/THIRD_PARTY_LICENSES.md
  ok       Info.plist version 0.4.1 equals the workspace version
  ok       LSMinimumSystemVersion 13.0
  ok       binary deployment targets checked with vtool (all <= 13.0 unless reported above)

result: passed, 0 warning(s)
```


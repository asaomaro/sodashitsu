Linux desktop helper files were copied from the fixed source checkout `/workspaces/sodashitsu-main-live-assistant-agents/scripts/remote-desktop/` (not used at runtime). Source SHA-256 values:

- `linux-portal-helper.py`: `398341fe1077cc2f7cef5dbb8a0a2b2b521a758333280f7a7c99e4b7ce4bdc83`
- `linux-native-video.py`: `c7764b9b3541c81c1af6d22cb707b3e14ac61cf26d6b9b2cb32b0d48e7066e83`
- `linux-native-audio.py`: `6d783728a363e75283b933584da38baaf4010b891e989b9976fe06ebfd76b7b6`

Only `linux-portal-helper.py` is changed: control emits its actual state and sequence after the guarded transition and checks source revision before output. Video and audio modules are required by unconditional sibling imports; this inclusion does not enable or advertise video/audio capabilities. The original MIT copyright and permission notice are retained in `LICENSE.MIT`. Fixed source commit: `176b20258b2082fa92b70abebc07e08e3023caef`; original license: repository `LICENSE`. Include this notice with redistributed helper assets and in the bundled license notices.

The JPEG header probe uses pinned `imagesize` 0.15.0 (https://github.com/Roughsketch/imagesize), under MIT; its original notice is retained in `LICENSE.imagesize` and must accompany binary distribution. No image decoder source is vendored here.

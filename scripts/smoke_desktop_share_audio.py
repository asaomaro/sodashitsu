#!/usr/bin/env python3
"""Real PulseAudio + X11 + Chromium Vue E2E smoke for T8.16.audio.

Verifies:
1. allowAudio: true policy setting & ready advertisement on linux-x11
2. Real 440Hz sine playback into WSLg RDPSink captured via RDPSink.monitor as
   non-silent "SDAU" 48kHz stereo S16LE binary packets over /api/v1/desktop-share
3. audio_control(enabled=false) immediate stop & 0 residual capture ffmpeg
4. Mid-stream enabled:false policy revoke -> live WS disconnect & 0 residual
   capture ffmpeg + 0 residual linux-x11-helper.py
5. allowAudio: false boundary -> audio_control(enabled=true) returns
   audio_status=unavailable, 0 "SDAU" packets, 0 capture ffmpeg, clean stop reap
6. Real Chromium Vue verification: DesktopSettings allowAudio checkbox +
   RemoteDesktopWindow audio toggle receiving real chunks + stop + pageErrors=0
"""

from __future__ import annotations

import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import smoke_desktop_share_x11 as x11_smoke  # noqa: E402
fixture = x11_smoke.fixture


def count_capture_ffmpeg() -> int:
    res = subprocess.run(["ps", "-eo", "args"], capture_output=True, text=True, timeout=10)
    return sum(
        1
        for line in res.stdout.splitlines()
        if "/usr/bin/ffmpeg" in line and "-f pulse" in line and "-f s16le" in line
    )


def parse_sdau(data: bytes) -> tuple[int, int, float, bytes]:
    assert len(data) >= 28 and data[:4] == b"SDAU", f"bad SDAU prefix: {data[:8]!r}"
    assert data[4:8] == b"\x01\x00\x00\x00", f"bad SDAU version/reserved: {data[4:8]!r}"
    gen, seq, ts = struct.unpack(">IId", data[8:24])
    assert gen >= 1 and seq >= 1 and ts >= 0 and ts == int(ts), (gen, seq, ts)
    pcm = data[24:]
    assert 0 < len(pcm) <= 8192 and len(pcm) % 4 == 0, len(pcm)
    return gen, seq, ts, pcm


def pcm_peak(pcm: bytes) -> int:
    samples = struct.unpack(f"<{len(pcm) // 2}h", pcm)
    return max((abs(s) for s in samples), default=0)


def start_tone_player(pulse_server: str, duration_s: int = 25) -> subprocess.Popen:
    env = {
        "PATH": "/usr/bin:/bin",
        "PULSE_SERVER": pulse_server,
        "LANG": "C.UTF-8",
    }
    return subprocess.Popen(
        [
            "/usr/bin/ffmpeg",
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            f"sine=frequency=440:duration={duration_s}",
            "-f",
            "pulse",
            "RDPSink",
        ],
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def wait_zero(fn, label: str, timeout_s: float = 5.0) -> None:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline and fn() > 0:
        time.sleep(0.1)
    assert fn() == 0, f"residual {label} processes: {fn()}"


def verify_chromium_audio_vue(url: str, token: str) -> dict:
    script = f"""
import {{ chromium }} from '@playwright/test';
const browser = await chromium.launch({{ headless: true }});
const page = await browser.newPage({{ viewport: {{ width: 1280, height: 800 }} }});
const pageErrors = [];
page.on('pageerror', e => pageErrors.push(String(e)));
await page.goto({json.dumps(url)}, {{ waitUntil: 'domcontentloaded' }});
const tokenInput = page.locator('input[type="password"], input[placeholder*="token" i], input[name="token"]').first();
await tokenInput.waitFor({{ timeout: 15000 }});
await tokenInput.fill({json.dumps(token)});
await page.keyboard.press('Enter');
await page.locator('.app-shell').waitFor({{ state: 'visible', timeout: 15000 }});

// Create workspace so ViewerTabBar is active
await page.locator('button[data-sidebar-act="new"]').click();
const newMenuItem = page.locator('[role="menuitem"]').first();
await newMenuItem.waitFor({{ state: 'visible', timeout: 5000 }});
await newMenuItem.click();
const createDialog = page.locator('dialog[open]').first();
if (await createDialog.isVisible({{ timeout: 3000 }}).catch(() => false)) {{
  await createDialog.locator('button[type="submit"], button:has-text("作成")').first().click();
}}
await page.locator('.xterm-helper-textarea').first().waitFor({{ state: 'attached', timeout: 10000 }});

// Open SettingsDialog and verify allowAudio checkbox is visible and checked
await page.locator('button[data-sidebar-act="menu"]').click();
await page.locator('[role="menuitem"]:has-text("設定")').first().click();
const dialog = page.locator('dialog[open][aria-labelledby="settings-title"]').first();
await dialog.waitFor({{ state: 'visible', timeout: 10000 }});
const audioCheckbox = dialog.getByLabel('システム音声の共有を許可');
await audioCheckbox.waitFor({{ state: 'visible', timeout: 10000 }});
const audioCheckboxChecked = await audioCheckbox.isChecked();
if (!audioCheckboxChecked) throw new Error('Expected allowAudio checkbox checked');
await page.keyboard.press('Escape');
await dialog.waitFor({{ state: 'hidden', timeout: 5000 }}).catch(() => {{}});
await page.waitForTimeout(300);

// Open RemoteDesktopWindow via ViewerTabBar and toggle audio on -> receive chunks -> stop
await page.locator('button[aria-label="接続ビューを追加・選択"]').click();
const desktopMenuItem = page.locator('.viewer-menu [role="menuitem"]:has-text("デスクトップ")').first();
await desktopMenuItem.waitFor({{ state: 'visible', timeout: 10000 }});
await desktopMenuItem.click();
await page.waitForTimeout(500);
const desktopTab = page.locator('button[role="tab"][aria-label="デスクトップ"]').first();
if (await desktopTab.isVisible() && (await desktopTab.getAttribute('aria-selected')) !== 'true') {{
  await desktopTab.click();
}}
const audioToggle = page.locator('[data-desktop-audio-toggle]');
await audioToggle.waitFor({{ state: 'visible', timeout: 15000 }});
await audioToggle.click();
try {{
  await page.waitForFunction(() => {{
    const btn = document.querySelector('[data-desktop-audio-toggle]');
    return Boolean(btn && Number(btn.getAttribute('data-audio-chunks') || '0') >= 3);
  }}, undefined, {{ timeout: 10000 }});
}} catch (e) {{
  const st = await page.evaluate(() => {{
    const btn = document.querySelector('[data-desktop-audio-toggle]');
    return {{
      status: btn?.getAttribute('data-audio-status'),
      chunks: btn?.getAttribute('data-audio-chunks'),
      pressed: btn?.getAttribute('aria-pressed'),
      alert: document.querySelector('[role="alert"]')?.textContent,
    }};
  }});
  throw new Error('audio chunks did not arrive: ' + JSON.stringify(st));
}}
const chunksReceived = Number(await audioToggle.getAttribute('data-audio-chunks') || '0');
await audioToggle.click();
await page.waitForFunction(() => {{
  const btn = document.querySelector('[data-desktop-audio-toggle]');
  return Boolean(btn && btn.getAttribute('aria-pressed') === 'false');
}}, undefined, {{ timeout: 10000 }});
await browser.close();
console.log(JSON.stringify({{
  ok: true,
  pageErrors: pageErrors.length,
  audioCheckboxChecked,
  chunksReceived,
}}));
if (pageErrors.length > 0) process.exit(1);
"""
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in ("DISPLAY", "WAYLAND_DISPLAY") and not k.startswith("SODA_")
    }
    res = subprocess.run(
        ["node", "--input-type=module", "-e", script],
        cwd=str(REPO_ROOT / "web"),
        env=env,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert res.returncode == 0, f"Chromium audio Vue check failed: stdout={res.stdout!r} stderr={res.stderr!r}"
    return json.loads(res.stdout.strip().splitlines()[-1])


def main() -> None:
    parser = argparse.ArgumentParser(description="Real PulseAudio + X11 desktop share audio E2E smoke (T8.16.audio)")
    parser.add_argument("--soda", default=str(REPO_ROOT / "target" / "release" / "soda"))
    args = parser.parse_args()

    os.umask(0o077)
    display = os.environ.get("DISPLAY")
    pulse_server = os.environ.get("PULSE_SERVER", "unix:/mnt/wslg/PulseServer")
    assert display, "DISPLAY must be set (e.g. DISPLAY=:98)"
    fixture.binary = Path(args.soda).resolve(strict=True)

    tone_proc = None
    try:
        with ExitStack() as stack:
            tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="soda-desktop-audio-")))
            os.chmod(tmp, 0o700)
            home = tmp / "home"
            home.mkdir(mode=0o700)

            tone_proc = start_tone_player(pulse_server, duration_s=30)
            time.sleep(0.5)

            srv_env = {
                "PATH": "/usr/bin:/bin",
                "HOME": str(home),
                "TMPDIR": str(tmp),
                "DISPLAY": display,
                "PULSE_SERVER": pulse_server,
                "LANG": "C.UTF-8",
            }
            _, url, token = stack.enter_context(fixture.server(tmp / "state", srv_env, home))
            cookie = x11_smoke.login(url, token)
            session = x11_smoke.extract_session(cookie)

            # 1. Enable allowAudio=true
            code, _, st0 = fixture.http(url, "GET", "/api/v1/desktop-settings", None, cookie)
            assert code == 200 and st0["nativePlatform"] == "linux-x11", (code, st0)
            code, _, st1 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": st0["revision"],
                    "policy": {
                        "enabled": True,
                        "allowInput": False,
                        "allowClipboard": False,
                        "allowAudio": True,
                    },
                },
                cookie,
            )
            assert code == 200 and st1["policy"]["allowAudio"] is True, (code, st1)
            rev1 = st1["revision"]

            # 2. Connect WS, start audio, receive non-silent SDAU PCM packets
            ws = x11_smoke.DesktopWs(url, session)
            stack.callback(ws.close)
            ws.send_json(
                {
                    "type": "start",
                    "machineId": "local",
                    "options": {"width": 640, "fps": 5, "quality": 60},
                }
            )
            ready = ws.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "ready" else None
            )
            assert ready["backend"] == "linux-x11" and ready["allowAudio"] is True, ready

            ws.send_json({"type": "audio_control", "enabled": True})
            status_run = ws.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "audio_status" and json.loads(d).get("state") == "running"
                else None
            )
            assert status_run["state"] == "running", status_run

            peaks = []
            seqs = []
            gen1 = None
            deadline = time.monotonic() + 8.0
            while len(peaks) < 5 and time.monotonic() < deadline:
                op, data = ws.recv_frame()
                if op == 2 and data[:4] == b"SDAU":
                    gen, seq, _ts, pcm = parse_sdau(data)
                    gen1 = gen
                    seqs.append(seq)
                    peaks.append(pcm_peak(pcm))
            assert len(peaks) >= 5, f"expected >=5 SDAU packets, got {len(peaks)}"
            assert max(peaks) > 500, f"expected non-silent 440Hz PCM audio, peaks={peaks}"
            assert seqs == sorted(seqs) and len(set(seqs)) == len(seqs), seqs

            # 3. audio_control(enabled=false) -> immediate stop & 0 residual capture ffmpeg
            ws.send_json({"type": "audio_control", "enabled": False})
            status_stop = ws.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "audio_status" and json.loads(d).get("state") == "stopped"
                else None
            )
            assert status_stop["state"] == "stopped", status_stop
            wait_zero(count_capture_ffmpeg, "capture ffmpeg after audio_control(false)")

            # 4. Re-enable audio then revoke enabled:false mid-stream -> WS disconnect & 0 residual processes
            ws.send_json({"type": "audio_control", "enabled": True})
            gen2_seen = False
            deadline = time.monotonic() + 8.0
            while not gen2_seen and time.monotonic() < deadline:
                op, data = ws.recv_frame()
                if op == 2 and data[:4] == b"SDAU":
                    gen, _seq, _ts, _pcm = parse_sdau(data)
                    if gen1 is not None and gen > gen1:
                        gen2_seen = True
            assert gen2_seen, "expected second-generation SDAU packet after audio re-enable"

            code, _, st2 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev1,
                    "policy": {
                        "enabled": False,
                        "allowInput": False,
                        "allowClipboard": False,
                        "allowAudio": False,
                    },
                },
                cookie,
            )
            assert code == 200, (code, st2)
            rev2 = st2["revision"]
            disconnected = False
            try:
                ws.recv_until(lambda _op, _d: None, timeout=5.0)
            except (EOFError, OSError):
                disconnected = True
            assert disconnected, "live audio WS did not disconnect on enabled:false"
            ws.close()
            wait_zero(count_capture_ffmpeg, "capture ffmpeg after enabled:false")
            wait_zero(x11_smoke.count_x11_helpers, "linux-x11-helper.py after enabled:false")
            time.sleep(0.3)

            # 5. allowAudio=false boundary -> audio_control(enabled=true) returns unavailable & 0 ffmpeg
            code, _, st3 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev2,
                    "policy": {
                        "enabled": True,
                        "allowInput": False,
                        "allowClipboard": False,
                        "allowAudio": False,
                    },
                },
                cookie,
            )
            assert code == 200, (code, st3)
            rev3 = st3["revision"]
            ws2 = x11_smoke.DesktopWs(url, session)
            stack.callback(ws2.close)
            ws2.send_json(
                {
                    "type": "start",
                    "machineId": "local",
                    "options": {"width": 640, "fps": 5, "quality": 60},
                }
            )
            ready2 = ws2.recv_until(
                lambda op, d: json.loads(d) if op == 1 and json.loads(d).get("type") == "ready" else None
            )
            assert ready2["allowAudio"] is False, ready2
            ws2.send_json({"type": "audio_control", "enabled": True})
            unavail = ws2.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "audio_status"
                else None
            )
            assert unavail["state"] == "unavailable", unavail
            ws2.send_json({"type": "audio_control", "enabled": False})
            stopped_unavail = ws2.recv_until(
                lambda op, d: json.loads(d)
                if op == 1 and json.loads(d).get("type") == "audio_status"
                else None
            )
            assert stopped_unavail["state"] == "stopped", stopped_unavail
            assert count_capture_ffmpeg() == 0, "ffmpeg spawned despite allowAudio=false"
            ws2.send_json({"type": "stop"})
            ws2.close()
            wait_zero(count_capture_ffmpeg, "capture ffmpeg after ws2 stop")
            wait_zero(x11_smoke.count_x11_helpers, "linux-x11-helper.py after ws2 stop")
            time.sleep(0.3)

            # 6. Re-enable allowAudio=true and verify real Chromium Vue audio toggle + chunks + stop
            code, _, st4 = fixture.http(
                url,
                "POST",
                "/api/v1/desktop-settings",
                {
                    "expected_revision": rev3,
                    "policy": {
                        "enabled": True,
                        "allowInput": False,
                        "allowClipboard": False,
                        "allowAudio": True,
                    },
                },
                cookie,
            )
            assert code == 200, (code, st4)
            browser_res = verify_chromium_audio_vue(url, token)
            wait_zero(count_capture_ffmpeg, "capture ffmpeg after browser close")
            wait_zero(x11_smoke.count_x11_helpers, "linux-x11-helper.py after browser close")

            print(
                json.dumps(
                    {
                        "ok": True,
                        "native_platform": "linux-x11",
                        "sdau_packets": len(peaks),
                        "pcm_peak": max(peaks),
                        "audio_stop_reaped": True,
                        "disable_midstream_reaped": True,
                        "allow_audio_false_rejected": True,
                        "browser": browser_res,
                    },
                    ensure_ascii=False,
                )
            )
    finally:
        if tone_proc is not None and tone_proc.poll() is None:
            tone_proc.kill()
            tone_proc.wait(timeout=5)


if __name__ == "__main__":
    main()

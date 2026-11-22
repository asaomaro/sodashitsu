# 検証 · LinuxのALSAで合成音声を再生する

固定候補 `c6e6635d` を外部の隔離worktreeでビルドした。Ubuntuの `aplay` を一時展開し、ファイルとnull PCMだけを試験に使った。利用中のスピーカーへの出力は行っていない。

- AC1。実VOICEVOX CORE 0.17.1の話者8で得た24 kHzの全PCM 45,056バイトが、実 `aplay` へ標準入力から渡り、明示・既定のALSA出力で一致した。実 `aplay` が末尾に加える端数は1周期未満の無音を確認した。
- AC2。SIGINT・SIGTERM、停止後に同じデバイスへの再生、期限、実 `aplay` の利用不可デバイスを検証した。出力用の子と同じ所有群の孫が止まり、無関係なプロセスは継続した。
- AC3。不正・期限切れ・取消済みの再生は出力を起動しない。WAVのファイルと標準出力、既存Pythonの所有と期限の回帰が通った。

## 配布CLIの起動確認

```text
smoke: 20261122-native-voice-alsa-playback
$ ./scripts/smoke --voice-alsa-playback

running 5 tests
.....
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 1184 filtered out; finished in 0.72s

ok CLI cancels blocked actual players on both signals, reaps them, resumes on the same device, and blocks invalid WAV or absent player
ok real VOICEVOX WAVE matches 45056 bytes of direct ALSA file/null PCM, including default and invalid device
$ ./scripts/smoke --voice-python-worker

running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.58s


running 2 tests
..
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 1187 filtered out; finished in 1.64s


running 1 test
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

ok voice CLI exits on SIGTERM with stdout physically blocked
ok voice CLI validates framed responses and only ends its owned processes
ok voice CLI generates full real CORE WAV files and stdout
$ /home/asaomaro/.cargo/bin/cargo fmt -- --check && git diff --check HEAD
smoke: pass (exit 0, 3 本)
```

## 標準入力を閉じて生存する子の負対照

```text
running 1 test
runtime::voice::player::tests::closed_input_stops_a_player_that_keeps_running --- FAILED

failures:

---- runtime::voice::player::tests::closed_input_stops_a_player_that_keeps_running stdout ----

thread 'runtime::voice::player::tests::closed_input_stops_a_player_that_keeps_running' (3391879) panicked at src/runtime/voice/player.rs:298:9:
assertion `left == right` failed
  left: Err(Timeout)
 right: Err(Input)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::voice::player::tests::closed_input_stops_a_player_that_keeps_running

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 3 filtered out; finished in 2.00s

error: test failed, to rerun pass `--lib`
```

## 再生期限と完了が同時に成立する負対照

```text
running 1 test
runtime::voice::player::tests::deadline_wins_when_playback_finishes_on_the_same_tick --- FAILED

failures:

---- runtime::voice::player::tests::deadline_wins_when_playback_finishes_on_the_same_tick stdout ----

thread 'runtime::voice::player::tests::deadline_wins_when_playback_finishes_on_the_same_tick' (3399671) panicked at src/runtime/voice/player.rs:315:9:
assertion `left == right` failed
  left: Ok(true)
 right: Err(Timeout)
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    runtime::voice::player::tests::deadline_wins_when_playback_finishes_on_the_same_tick

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.00s

error: test failed, to rerun pass `--lib`
```

負対照では一時Cargoパッケージに現物の再生処理とChildGroupを写し、それぞれ該当する修正だけを外して再ビルドした。修正を戻したソースを `cmp` で照合し、再ビルドと該当テストの成功を確認した。

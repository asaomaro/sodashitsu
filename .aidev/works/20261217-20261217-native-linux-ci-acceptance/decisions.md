# Decisions: 20261217-20261217-native-linux-ci-acceptance

## D1: GitHub Actions `ubuntu-latest`（非 WSL ネイティブ Linux）での正式検証
- **背景**: 2026-12-17 のユーザー指示（「1, 2 の順で」）に基づき、GitHub Actions の `ubuntu-latest`（非 WSL Ubuntu 24.04 x86_64 GNU 仮想マシン）上で非 WSL Linux ネイティブ 4 項目（`T11.01.linux-core`, `T11.01.linux-full`, `T11.02.linux-native`, `T11.03.linux-native`）を正式検証した。
- **検証境界**: 非 WSL カーネル（`WSL_DISTRO_NAME` / `WSL_INTEROP` 未設定、`/proc/version` に `microsoft`/`wsl` 非含有）を各ジョブ冒頭で機械検証した。

## D2: 公開 Node 参照コミット `adb7e3f5`（`= 176b2025~1`）の使用
- **事実**: `asaomaro/sodashitsu-ts` の GitHub `main` HEAD は `adb7e3f5470ec0f88c6f45e4823666ac8002e34e` であり、ローカル参照 `176b20258b2082fa92b70abebc07e08e3023caef` との差分は拡張テスト 2 ファイルのみ（ランタイム完全同一）。
- **判断**: `tools/perf/node_reference_artifact.py` に既定 `176b2025...` の `--reference-commit` オプションを追加し、`tools/perf/linux_paired_idle.py` は provenance の `sourceCommit` を継承する形として後方互換性を維持しつつ CI での正式比較を可能にした。

## D3: コア配布 2 版（v1 `c4a7598f` → v2 `8ace8e1d`）の実バイナリ差分検証
- **判断**: `scripts/smoke_linux_release.py` の `bin/soda` SHA-256 差分検証を満たすため、`c4a7598f`（`clipboard.rs` 修正前）と `HEAD` の 2 版を実ビルドして本物のバージョン更新を検証した。

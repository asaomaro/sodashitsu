# 検証記録 — Vueの接続先担当依頼

## 開発中の確認

新規4件を含むVueの対象12件、型検査、配布アセットのビルドが通過した。開発用の実Chromiumでは、実OpenSSH先で両SDKが登録した5件の一覧、A画面の切断、承認の連打と応答の喪失、同じ操作IDの照会、実PTYの起動を確認した。Aの保存済みフォーカスを別のペインにした後も、ブラウザーは承認結果が指したペインを表示した。

## 失敗の証跡

初回の隔離環境では、`pnpm` の起動場所が `web` の外だったため、Corepackは既定版を選んだ。配布用コマンドを既存の `--machine-web` と同様に `web` 内で実行する形へ戻した。[実出力](external-pnpm-failed.log) [検証情報](external-pnpm-failed.json)

```text
Downloading the pnpm 12.21.0 binary for linux-x64...
Error: ERR_PNPM_BAD_PM_VERSION

  × This project is configured to use 12.10.1 of pnpm. Your current pnpm is
  │ v12.21.0
  │ Corepack invoked pnpm with this version, and pnpm does not switch versions
  │ when running under corepack.
smoke: fail (exit 1)
```

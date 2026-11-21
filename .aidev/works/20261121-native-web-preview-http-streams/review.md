# 独立点検 · 許可済みWebプレビューのHTTP転送

## Requirements

R1 should 4。受理前の転送とその所有、実アプリの要求、リダイレクトと容量・期限の境界、実SSHの本文保留・旧ID・Aを具体化した。

Requirements R2の残指摘は0件。

## Design

R1 should 4。各操作・結果・拒否、ヘッダー、ストリーム枠と無操作期限、実I/Oと物理回線の観測を明記した。

Design R2の残指摘は0件。

## Architecture

R1 should 3。受理・期限更新と終了通知、終端未読の枠と送出、Bの物理停止とAの同一ストリーム・端末の観測を明記した。

Architecture R2の残指摘は0件。

## Tasks

R1 should 4。要求・応答のサイズ試験、実I/Oと枠回収、大きいWS中継と個別失効、実OpenSSHの順序を明記した。

R2 should 1。Bで停止するのは記録したストリームの読取り本文フレームとし、元WSへの未着を別途観測する。

Tasksの修正箇所の再確認は残指摘0件。

## タスク点検ログ

T1 R1 should 1。生の引用符で最大パスのJSONが膨張するため拒否し、`%22` を許可した。負の対照は `unescaped URI quotes are invalid` で失敗し、修正後は最大ヘッダーとパスを含むRustプロトコル15件が通過した。

T1 R2の残指摘は0件。

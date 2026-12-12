## 変更内容 / Summary

<!-- 何を、なぜ変更したか / What changed and why? -->

## 検証 / Verification

<!-- 実行したコマンドと結果を記載してください。未実施なら理由を記載してください。 -->
<!-- List commands/results, and note any checks not run. -->
<!-- 停止を期待する例は、理由・位置・停止前の出力を照合 / For expected stops, compare reason, location and prior output. -->
<!-- CI の変更は比較した実行 URL、待ち時間、処理時間を記載 / For CI changes, link comparable runs and report queue and execution times. -->

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test --lib`
- [ ] 変更に関係するテスト・実行経路を確認した / Checked relevant tests and execution routes
- [ ] 該当する場合、日英ドキュメントを更新した / Updated Japanese and English docs where applicable

## 影響する経路・制限 / Affected routes and limitations

<!-- run/IR、MIR/SSA、VM、C、LLVM、QBE、Wasm、Native、OSなど。該当なしならその旨を記載。 -->
<!-- Mention affected routes, operating systems, known limitations, or N/A. -->

<!-- ログや設定を添付する前にパスや秘密情報を確認 / Review logs and configuration for private paths and secrets before sharing. -->

## 関連Issue / Related issues

<!-- Closes #123, Related to #456 など（任意） -->

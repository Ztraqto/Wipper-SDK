# Wipper SDK 利用規約

[English](#terms-of-use-of-the-wipper-sdk)

この規約は、Wipper SDK の配布物 (Releases の zip) の `lib` フォルダーに入っている、ビルド済みのファイルのものです。

- Wipper Engine: `wipper-engine.exe` (Windows)、`wipper-engine` (macOS)
- SDK のライブラリ: `wipper_sdk.dll`、`wipper_sdk.dll.lib` (Windows)、`libwipper_sdk.dylib` (macOS)

SDK のソースコード (ヘッダーとサンプルを含む) は、この規約の対象ではありません。MIT ライセンス ([LICENSE](LICENSE)) だけに
従います。Engine のソースコードも、この規約の対象ではありません。

## できること

- どなたでも、これらのファイルを無料で使い、複製し、再配布できます。ファイルだけでも、自作の製品と一緒でも、商用でも
  非商用でもかまいません。
- 許可を取ること、連絡すること、料金を払うことは必要ありません。
- コード署名と公証、macOS のユニバーサルバイナリから片方のアーキテクチャだけを取り出すことができます。
- 製品を使う人は、製品に入っている Engine を、新しい公式の Engine に置き換えられます。

## 条件

1. **SDK のバージョンの明記**: これらのファイルを入れた製品を配るときは、その製品に入っている Wipper SDK のバージョンを、
   使う人が見つけられる場所に書いてください。バージョン情報の画面、説明書、製品ページ、付属のテキストファイルなど、
   どれか 1 つでかまいません。次の行をそのまま使えます。

   ```text
   この製品は Wipper SDK 1.1.2 を使用しています。
   ```

   製品に入れず、Engine や zip をそのまま渡すだけのときは、書く必要はありません。
2. **第三者のソフトのライセンス表示**: 再配布するときは、Engine には `ENGINE-THIRD-PARTY-NOTICES.txt` を、ライブラリには
   `THIRD-PARTY-NOTICES.txt` を一緒に渡してください。

## お願い (条件ではありません)

- SDK のソースコードだけを使い、上のビルド済みのファイルを入れていない製品でも、SDK のバージョンを書いていただけると助かります。
- 使う人が製品の Engine を新しい公式の Engine に置き換えるのを、妨げないでください。

## 保証

これらのファイルは現状のまま提供され、保証はありません。使用や再配布によって生じた損害について、Ztraqto は責任を負いません。

Copyright (c) 2026 Ztraqto

---

# Terms of use of the Wipper SDK

These terms are for the built files in the `lib` folder of the Wipper SDK's packages (the zips in Releases):

- the Wipper Engine: `wipper-engine.exe` (Windows), `wipper-engine` (macOS)
- the SDK's library: `wipper_sdk.dll`, `wipper_sdk.dll.lib` (Windows), `libwipper_sdk.dylib` (macOS)

They do not cover the SDK's source code (with its header and examples), which is under the MIT licence
([LICENSE](LICENSE)) alone. Nor do they cover the Engine's source code.

## What you may do

- Anyone may use, copy and redistribute these files free of charge, by themselves or with their own product,
  commercial or not.
- No permission, notice or fee is needed.
- You may sign and notarize them, and take one architecture out of the macOS universal binaries.
- Users of a product may replace the Engine in it with a newer official one.

## Conditions

1. **State the SDK's version**: a product that ships these files states the version of the Wipper SDK it contains, where
   its users can find it. One place is enough: an about screen, the manual, the product page or an accompanying text
   file. You may copy this line:

   ```text
   This product uses Wipper SDK 1.1.2.
   ```

   Passing the Engine or the zip on as it is, without a product, needs no such statement.
2. **Third-party notices**: when you redistribute the files, pass on `ENGINE-THIRD-PARTY-NOTICES.txt` with the Engine
   and `THIRD-PARTY-NOTICES.txt` with the library.

## Requests (not conditions)

- If your product uses only the SDK's source code and ships none of the built files above, we would still appreciate it
  if you stated the SDK's version.
- Please do not keep users from replacing the product's Engine with a newer official one.

## No warranty

These files are provided as they are, without warranty of any kind. Ztraqto is not liable for any damage that arises from
using or redistributing them.

Copyright (c) 2026 Ztraqto

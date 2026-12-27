# Wipper SDK 利用規約

[English](#terms-of-use-of-the-wipper-sdk)

この規約は、Wipper SDK の配布物 (Releases の zip) の `lib` フォルダーに含まれているビルド済みファイルに適用されます。

- Wipper Engine: `wipper-engine.exe` (Windows)、`wipper-engine` (macOS)
- SDK ライブラリ: `wipper_sdk.dll`、`wipper_sdk.dll.lib` (Windows)、`libwipper_sdk.dylib` (macOS)

SDK のソースコード (ヘッダーおよびサンプルを含む) はこの規約の対象外であり、MIT ライセンス ([LICENSE](LICENSE)) のみが
適用されます。Engine のソースコードもこの規約の対象外です。

## できること

- どなたでも、これらのファイルを無料で使用・複製・再配布できます。ファイル単体でも自作の製品と一緒でも、商用・非商用を
  問いません。
- 許可の取得、連絡、料金の支払いは不要です。
- コード署名や公証を行うこと、および macOS のユニバーサルバイナリから片方のアーキテクチャのみを抽出することができます。
- 製品のユーザーは、製品に含まれている Engine を、より新しい公式の Engine に置き換えることができます。

## 条件

1. **SDK バージョンの明記**: これらのファイルを含む製品を配布する場合は、その製品に含まれる Wipper SDK のバージョンを、
   ユーザーが見つけられる場所に明記してください。バージョン情報画面、マニュアル、製品ページ、付属のテキストファイルなど、
   いずれか 1 か所でかまいません。次の文面をそのまま使用できます。

   ```text
   この製品は Wipper SDK 1.1.2 を使用しています。
   ```

   製品に含めず、Engine や zip をそのまま渡すだけの場合は、明記する必要はありません。
2. **第三者ソフトウェアのライセンス表示**: 再配布する場合は、Engine には `ENGINE-THIRD-PARTY-NOTICES.txt` を、ライブラリには
   `THIRD-PARTY-NOTICES.txt` を併せて配布してください。

## お願い (条件ではありません)

- SDK のソースコードのみを使用し、上記のビルド済みファイルを含まない製品であっても、SDK のバージョンを記載していただけると幸いです。
- ユーザーが製品内の Engine をより新しい公式の Engine に置き換えることを妨げないでください。

## 無保証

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

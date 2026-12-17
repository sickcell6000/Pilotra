# 低壓電源試算的 Rust 補充工具

[結果與適用範圍](../../reports/parity/verification/REGULATOR.md)　·　[接點幾何與分流](../../reports/parity/verification/CONTACTS.md)

僅供分析既有離線資料與固定等效電路。這些工具沒有網路、板端驅動、充電設備或電源控制。校核環境為 Linux x86-64、Rust 1.100.1、ngspice 42（KLU）、sha256sum。使用新的輸出目錄，依本目錄及專案內相對路徑讀取輸入。與 Windows 版的雙端通訊重跑分開。

## 既有幾何與已完成案例的重算

從 `pilot-b1` 或補充包的頂層執行。以下命令假設系統有可原生編譯及執行的 Rust 工具鏈。離線編譯不需網路。端點測試需要同層的 bench、sense 和 reports 資料。

```sh
out=$(mktemp -d)
rustc --edition=2021 -O verify/power/sharing.rs -o "$out/sharing"
"$out/sharing" "$out/review"
cmp "$out/review/host.csv" reports/parity/verification/contacts/host.csv
cmp "$out/review/peripheral.csv" reports/parity/verification/contacts/peripheral.csv
sh verify/power/run-endpoints.sh
rustc --edition=2021 -O verify/power/budget.rs -o "$out/budget"
"$out/budget" "$out/cross.csv"
cmp "$out/cross.csv" reports/parity/verification/regulator/cross.csv
```

- [sharing.rs](sharing.rs)嵌入[供電矩陣](terminals.csv)，以固定 20 °C 銅阻計算六個正端與兩個周邊端的電流。
- [run-endpoints.sh](run-endpoints.sh)在新建立的暫存目錄複製舊版離線試算程式所需檔案，加入 [endpoints.rs](endpoints.rs) 的一個測試，使用原有穩態求解器與[接地矩陣](returns.csv)。輸出位置見最後一行。可與[端點表](../../reports/parity/verification/contacts/endpoints.csv)比較。測試使用的是精簡的電阻矩陣，沒有重新網格化 CAD。
- [budget.rs](budget.rs)讀取封存的端點表、72 個電容階躍及 18 個正式切換摘要，逐一檢查鍵值和基準再合併為 432 列。更新輸入後須另存結果、檢查差異並重新編譯，不能沿用舊版判定。

## 調節器的原始供應商模型

由使用者自行依 [TI 產品頁](https://www.ti.com/product/TPSM53604#design-tools-simulation)的條款取得 [SNVMC56](https://www.ti.com/lit/zip/SNVMC56)，將未修改的 `TPSM53604_TRANS.LIB` 路徑放入環境變數 `TI_LIB`。本資料包不附該模型。ZIP 的 SHA-256 為 `631b5379eba6c3a393d91916dd41633be5f8ae02907d6958d647cc31778da40d`。原檔與相容性版本的 SHA-256 均由 [study.rs](study.rs)檢查。版本或換行不同會停止，不會任意接受其他輸入。轉換處理參數嵌套括號、續行、換行及小數點間的空白。未證明轉換前後在所有專用語法上的行為相同。

```sh
out=$(mktemp -d)
rustc --edition=2021 -O verify/power/study.rs -o "$out/generate"
rustc --edition=2021 -O verify/power/buck-trace.rs -o "$out/reduce"
"$out/generate" "$TI_LIB" "$out/runs"
"$out/reduce" --header
(
    cd "$out/runs/a3" || exit 1
    ngspice -b -r trace.raw -o solve.log trial.cir &&
    "$out/reduce" 180 160 160 0
)
```

必須在該案例目錄執行，讀取該處的 `.spiceinit`。每組獨立計算，務必確認日誌已正常完成到終點。若發生停止、求解不收斂、警告或額外資料欄位，先查差異。上述是已重新跑過的 a3 範例。產生器只在新目錄建立 33 組案例，以下為各自的讀取引數。

| 案例 | 第一個階躍、保持、返回後時間（µs）及模式 | 分析目標 |
| --- | --- | --- |
| c01–c18，c09 由 a3 取代 | `180 160 160 0` | 18 組負載 |
| a1–a6 | `180 160 160 0` | 6 組求解器設定，重複計入的 a3 只求解一次 |
| vendorN、vendorD | `180 200 180 0` | TI 圖 8-4 情境 |
| coldA–coldH | `5420 160 160 1` | 只使用到 5,100 µs 的冷啟動指標 |

[buck-trace.rs](buck-trace.rs)只讀本機 ngspice 產生的八通道、實數、小端序二進位結果。以線性插值求交點，時間加權積分處理不等距取樣。[settle.rs](settle.rs)提供 `"$out/reduce" --startup-window`，只在已求解的 coldA–coldH 目錄使用。欄位依[冷啟動回穩表](../../reports/parity/verification/regulator/settles.csv)去掉最左案例名後排列。冷啟動 C–H 用空載或電阻，5,100 µs 以後不作階躍成效解讀。案例 A 到截止時間未達標，尾段資料不採用。原始檔含日期等標頭，不應要求重算後原始檔雜湊相同。應比較數值及記錄版本，保留所有失敗案例。

```sh
for f in sharing study buck-trace budget
do
    rustc --edition=2021 --test -D warnings -O "verify/power/$f.rs" -o "$out/test-$f" &&
    "$out/test-$f" || exit 1
done
```

本次獨立執行 3 個分流測試、2 個產生器測試、5 個波形判讀測試、3 個餘裕測試，加上暫存工作區的 1 個端點測試。這 14 個測試與主工作區 84 個離線測試分開計算。供應商確認與實板驗收尚未完成。

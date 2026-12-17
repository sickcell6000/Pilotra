# Pilot B1　文件證據審查

**2026-12-15，尚無硬體放行結論。** [三頁 PDF](../output/pdf/Pilot-B1.pdf) 和 [互動版](../Pilot-B1.html#evidence) 說明目前的設計與證據邊界。

## 審查的對象

這裡檢查一份報告能否支持特定主張。沒有實車試驗、營運商帳單、車主個資、設備輸入、對外通訊或控制輸出。三類主張目前都欠缺獨立實證，無法核定。單元測試通過只說明這個分類程式依預定規則運作。

| 主題 | 依序判讀的四項資料 | 專案現況 |
| --- | --- | --- |
| AUTH 帳務授權 | 本人核准、授權範圍、帳單歸屬、稽核紀錄 | 未驗證 |
| PHYSICAL 實測一致性 | 獨立來源、紀錄有效性、狀態相符、方向經授權 | 未驗證 |
| STOP 停止確認 | 事件紀錄、停止回報、獨立的結束佐證、最終紀錄一致 | 未驗證 |

## 合成資料

每個主題有 81 組排列。三個主題共 243 筆，使用相同的三值分類。這些排列刻意涵蓋所有選項，無法推估設備的錯誤發生率。詳細欄名見 [items.txt](items.txt)。[examples.csv](examples.csv) 依主題與 `example` 編號辨識紀錄，編號從 00 到 80。網頁用 01 到 81 標示閱讀順序，選取後右側另顯示對應的 ID。

| 原始值 | 含義 |
| --- | --- |
| supported | 有紀錄支持這項主張 |
| missing | 缺少相應紀錄 |
| contradicted | 有紀錄與主張相反 |

有相反紀錄時，分類為有矛盾（conflict）。否則只要缺一項，分類為證據不足（insufficient）。四項皆支持時只標記紀錄一致（consistent）。紀錄一致也無法證明來源真實、電氣安全或操作獲准。

## 可重現性

[獨立 Rust 原始碼](src/main.rs) 只需要標準函式庫。這一個子專案使用自己的 Cargo 工作區與鎖檔，沒有對設備專案的依賴。以下指令只適用於這個文件審查目錄。

```text
cargo test --locked --offline
cargo run --locked --offline --quiet
```

輸出是內建資料的 CSV。[八項測試](checks.txt) 涵蓋完整性、矛盾優先順序、缺少核准及缺少獨立佐證。Linux 下的一般與最佳化建置、Windows 下的最佳化建置輸出逐位元組相同。輸出檔使用 UTF-8 和 LF。`examples.csv` 的 SHA-256 為 `2752b898fe333382a50812be24bf45d8c898d1e6e857e4fa109b56637e4c91a7`。

## 範圍與出處

研究背景可見 [USENIX WOOT ’26 論文](https://www.usenix.org/conference/woot26/presentation/chen) 和 [第 7 節的防護討論](https://www.usenix.org/system/files/woot26-chen.pdf#page=10)。這裡採用的四欄規則與合成資料是本專案的文件示例。論文的實驗結果屬於作者的研究樣本，未套用至本專案。

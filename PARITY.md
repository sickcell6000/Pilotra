# Pilot B1　正常直流充電通訊與低壓打樣審查

**2026-12-15　HOLD，暫緩投板。** 公開版 pyPLC 的受測車端決策已在 Rust 雙端配對中重現。現在可以在 Windows 上離線看完整過程、修改 Rust 重跑，並向台灣廠商詢問可行性。尚未完成可獨立工作的成品板、裝置更新機制或實體互通驗收。

[逐輪互動報告](reports/parity/Pilot-Parity.html)　·　[感測回報時序](output/Pilot-Sampling.html)　·　[電源圖表](output/Pilot-Power.html)

[五頁詢證單](output/pdf/Pilot-Vendors.pdf)


先看 [Demo 的每輪請求與回覆](reports/parity/turns.csv)，再比較 [DriverStop 與 StationStop 的動作時間](reports/parity/actions.csv)。想估打樣風險可直接跳到[五項審查](#五項審查)。[證據索引](reports/parity/verification/README.md)列出測試方法和判定範圍。

## 這次在 Rust 補了什麼

預設對照 [uhi22/pyPLC 的 b94eac9](https://github.com/uhi22/pyPLC/tree/b94eac949cf80cbb359a5b02eb33b30b16479c9e)。沒有使用個人修改版、車輛或充電樁資料。只測一般直流充電、模擬外部授權及其等待和保護收尾，沒有實際支付、TLS 憑證流程、Plug & Charge 或 ISO 15118-20。車端以 DIN SPEC 70121 為直接參考，ISO 15118-2 套用同一套決策作延伸比較。

[新入口 parity-check](model/src/bin/parity-check.rs)使用[實際交換訊息的雙端模型](model/src/bench/session/compat.rs)。EVCC 和 SECC 各自維護狀態，透過程式記憶體中的鏈路、IPv6、UDP、TCP、V2GTP 與 EXI 傳遞資料。SLAC 與導引的物理條件由模型提供。所有資料都在本機，沒有連線到真實網卡，沒有產生可供外部設備重送的流量檔。

| 舊版差異 | 新的受測行為 | 判定依據 |
| --- | --- | --- |
| 鎖定和線纜檢查的先後 | 先進入導引 C 並要求鎖定，取得回報後才進行線纜檢查。基準為 2,940、2,970 ms。 | [車端原始分支](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L440-L478) |
| 等候外部授權、充電參數、線纜檢查 | 使用 30 ms 節拍與原輪詢邊界。第 120、60、61 次才就緒都能完成。各自逾期會收尾。 | [逐例回歸測試](model/src/bench/session/compat/regressions.rs) |
| 預充及回報 | 比較車端電池與樁端讀值，差值必須小於 10 V。模擬電壓依序為 0、120、160、200、208、216、224 V。另等虛擬回授成立才進入供電請求。 | [車端預充與等待](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L530-L615)及[虛擬負載](model/src/bench/hardware/clocked.rs) |
| 電流需求 | 保留 270 V、10 A 的請求與 230 V 模擬讀值的差別。第一筆電流回報為 0 A，下一輪起為 10 A。虛擬電表獨立積分。 | [上游模擬量測](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L463-L500) |
| 哪一端要求停充 | 車端主動停止或電量先達標時，依序完成停止、焊死偵測、會話結束。樁端回報停機時走保護收尾。沒有收到的三輪不補造，也不計為正常完成。 | [電流回覆決策](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L657-L720)及[保護收尾](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L767-L809) |
| 停止回覆延遲 | 本版明確選 1,000 ms，按 30 ms 取整後為 1,020 ms。測了多個非整步輸入及回覆期限邊界。 | [設定檢查](reports/parity/verification/pyplc-settings.csv) |

**上游設定的特殊情況**　[範本](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/doc/pyPlc.ini.template)沒有 `pre_powerdelivery_stop_delay_s`。[讀取函式](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/configmodule.py#L11-L19)遇到缺少欄位會要求退出。欄位存在但留空，才會經過[樁端轉換失敗的備援](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L235-L243)。以隔離的設定測試分別核對缺欄、空白、0、0.25 和 1.0 秒。Rust 為了正常完成流程而明選 1 秒，實機規格仍需定案。

### 雙端實際跑出的結果

| 基準案例，每個協定各跑一次 | 處理完的問答 | 應用時間 | 虛擬電量 | 結果 |
| --- | ---: | ---: | ---: | --- |
| Demo　達到範例電量 | 93 | 14.55 秒 | 2.741 Wh | 72 輪電流需求，正常結束 |
| DriverStop　車端要求停 | 29 | 10.71 秒 | 0.288 Wh | 正常結束 |
| StationStop　樁端要求停 | 26 | 12.54 秒 | 0.268 Wh | 保護收尾，無 SessionStop |
| WaitForReady　較晚就緒 | 99 | 19.95 秒 | 2.741 Wh | 正常結束 |
| LastReady　最後一次就緒 | 328 | 226.05 秒 | 2.741 Wh | 正常結束 |
| 授權、參數、線纜、鎖定、預充、閉合等六種等待逾期 | 每種 7–124 | 8.01–111.30 秒 | 0 Wh | 分別進入保護收尾，未進入供電 |

- [22 組基準](reports/parity/sessions.csv)共處理 1,860 輪、3,720 份 EXI，含 8 組正常結束及 14 組預期中止。每組另有 520 ms 的模型鏈路準備。Demo 從 20% 開始，虛擬命令成立後每 30 ms 加 0.5 個百分點，98.5% 時進入停止判斷。這是加速情境，不可用來估計實車的充電速度。
- [3,168 組時序](reports/parity/timing.csv)涵蓋每向 30–360 ms 的 144 種配對。兩種協定各 11 個案例，決策一致的兩端結果合併為 1,584 列。214,966 輪已處理，另有 72 輪在進入逾期收尾時尚未處理。傳輸文件共 430,076 份，已用另一套 C 實作核對。
- [30 組差異](reports/parity/verification/extra-feedback.csv)是有意保留的回授等待。請求 300、330、360 ms 而回覆只要 30 ms 時，某些案例的模擬負載還未就緒。與立即回報相比，確認回授一律多等 30 ms。每一協定有 12 組總歷時增加 30 ms，另 3 組少一輪電流需求，總歷時反而縮短 330 ms。以相同回授條件比較，受測狀態與時間全部吻合。這份表每列代表兩種協定。
- [88 組非零量測變化](reports/parity/measurements.csv)共 7,440 輪、2,366 筆回報電壓與基準不同，決策與虛擬電表均符合預期。各測試集合有交集，不應加成不同實驗的總數。
- [原始判斷複核](reports/parity/verification/pyplc-observations.csv)另行執行選定的 27 個車端函式，再加上樁端一般充電的選定判斷。另將[樁端前四個階段](reports/parity/verification/station-openings.csv)按同一時序表比對，12,672 輪的啟動決策與模型時間相符。設備、連線和編解碼用合成值替代，沒有啟動完整 Python 程式。詳見[函式範圍與差異](reports/parity/verification/README.md)。
- **仍無實體釋放證據。** 基準的 8 組正常收尾在 WeldingDetection 取得的最後一筆模擬電壓均為 230 V。這是下一拍衰減前的讀值。後續會話結束、模擬輸出歸零或 `Released` 事件都無法證明實體電壓已下降、接點已斷開或可以解鎖。所有列都保留 `physical_release=NOT_VERIFIED`。

舊的 [normal-check](NORMAL.md)保留 270 組較通用的電池、降額、功率限制與終止情境，含原先不同的樁端停止順序，供迴歸比較。判讀本次 pyPLC 相容性請以 **parity-check** 為準。兩者沒有合併計數。

### 把感測回報加入雙端時序

[開啟互動圖](output/Pilot-Sampling.html)可以選擇協定、情境及兩端各自收到回報的時間。[sampling-check](model/src/bin/sampling-check.rs)沿用同一套 Rust 配對程式，加入模擬器的取樣延遲。這條路徑保留原始對照資料，另記等待造成的差異。

- **先等到看見 C。** 原先 Demo 在 2,940 ms 進入 C，2,970 ms 已問線纜檢查。用同一份虛擬觀測程式掃過 50 個起始位置，原定發問時都還沒有 C 的回報。若鎖定訊號也在變化，必須等到連續穩定的讀值。
- **停止與後續診斷分開。** 收到停止回覆的同一拍就記錄模擬斷開。後續診斷另等 B 的回報。整體正常結束時間比原基準多 60 至 150 ms，若鎖定訊號在 C 後 30 ms 才變化則多 210 至 270 ms。這些區間是基本雙向各 30 ms 的離線結果。
- **兩套共 1,048 組。** 416 組正常結束，632 組依預期走保護收尾。完整雙方向延遲表另含這批條件。量測視窗、串列傳輸假設及更長延遲的比較詳見[取樣驗證紀錄](reports/parity/verification/TIMING.md)。上述數字不能用來核定實體解鎖條件。
- **感測程式從重設連續跑到收尾。** 另跑了 8 條長時間序列共 2,152 份回報。其中 4 條在回到 B 時比短視窗預估相差一拍，仍在測試範圍內。依這些回報時間重跑的 [24 組雙端配對](reports/parity/verification/observer/duration-pairs.csv)均符合所選的正常案例。
- **納入主機排程。** [518,400 組配對](reports/parity/verification/observer/host-by-case.csv)中有 268,650 組正常結束、249,750 組依預期保護。只等車端的對照有 2,400 組在樁端看見 B 前就要求診斷。擴充模型等樁端自己的 B 後，這些情況都多等 30 ms 就能診斷，沒有延後模擬斷開。各套測試條件有重疊，不能把數字加總成互相獨立的驗收次數。

## 五項審查

下表分開列出能自行確認的部分與仍需要的證據。所有數字都是特定模型和測試條件下的結果，不能用來估計產品良率。詳見[逐項追蹤表](reports/parity/verification/decision-register.csv)。

| 項目 | 這次已完成 | 放行前仍缺 |
| --- | --- | --- |
| 1　板上 PLC | 對照原廠文件、兩款 BOM、角色、供電靜態連接及同步條件。候選為車端 I2PLCBMN-ISP-004-T、樁端 I2PLCBMN-ISE-004-T。 | **問原廠**　實際批次、韌體、直流環境同步要求、等效負載、供電峰值與供貨。沒有驗證真實 PLC 類比鏈路。 |
| 2　USB-C 供電與溫升 | 12,096 個直流條件中 9,800 個符合模型。另完成 1,008 組浪湧、576 組簡化階躍、448 組溫度敏感度及 33 次切換模型。432 個餘裕條件中 26 個為負。8 次冷啟動都未能證實單調上升。 | **內部與原廠**　核定 9 V／3 A 電源與線材範圍、輸入電容有效值、啟動、接點承載與散熱。原廠須提供額定、實際料號及峰值。 |
| 3　CP、PP 及可換線束 | 14,105 組 CP 波形。PP 原治具全數符合。若插座還會額外呈現其編碼電阻，則 15 個標稱條件中有 **9 個被判無效**。 | **問線束方**　四套交付件的板端等效值、負載分布、鎖定與回讀。拿到數據後重算，不預先放寬辨識門檻。 |
| 4　PCB、機構與組裝 | 原設計兩板均通過 ERC、DRC 和圖板一致性。重核裝配、絲印、過孔、鋼網、STEP 及主機底部。各 200 個主機焊盤和 4 個安裝孔對上 CM4IO。原 USB 掃描有 4／16 個角落超範圍。 | **問板廠及組裝廠**　確認疊構、TDR、填孔覆銅、腳距與首件檢驗、7 件通孔端子實物配合。 |
| 5　軟體、版本及驗收 | 完成上述雙端配對、獨立參考、三平台重現。兩種角色原有 10 次記憶體開機，另有 [12 次使用虛擬磁碟的 ARM64 開機](reports/parity/verification/observer/reboots.csv)，分別在半份檔案、尚未確認、確認後中斷再讀回。另驗證 32 筆[虛擬觀測](reports/parity/verification/observer/recap.csv)及 120 筆[線束量測回報](reports/parity/verification/observer/pp-recap.csv)。 | **內部仍需完成**　板上驅動與服務、整機映像、可驗證的更新與回退、量測和版本簽核。尚未接實體設備。 |

### 可能改變設計的四件事

1. **充電孔和槍線可能改變在位判定。** 以公開零件為例，車端 CCS1 和 CCS2 各有其編碼。B1 原治具本來就對車端狀態作了假設。若實際充電孔另使板端多看到一組編碼，兩種未插狀態和 CCS2 插入狀態都可能失配。將相同 30 個電路解經虛擬晶片取樣，再由 Rust 判讀，仍重現前述 9 個無效條件。這是條件式預警，目前沒有量過你的線束。請先取得交付組合的量測，不憑單一零件的型錄值認定必然失敗。[PP 對照](reports/parity/verification/sense/pp-inlets.csv)
2. **供電與啟動。** 模擬最重啟動組合可能超過 3 A。以零件典型曲線估算，最靠近調節器的兩顆輸入電容在 9 V 合計約 19.45 µF，低於資料表所列的 20 µF。計入第三顆則約 29.17 µF，仍須評估佈局寄生與最差偏壓。[8 次冷啟動](reports/parity/verification/REGULATOR.md)裡，1 次未達 4.75 V，7 次短暫回落後才持續高於門檻。相同電路只改數值設定就有差異，需要原生模型或實物複驗。[供電證據](reports/parity/verification/POWER.md)
3. **PLC 版本與直流設備的同步條件。** 原廠資料區分車端和樁端版本，純直流且沒有市電過零參考時的適用情形還缺供應商回覆。耦合元件標稱值也無法取代整個模組在 CP 上的等效負載。[原廠模組文件 §§12.2、13、15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) · [變更通知 §3.5](https://chargebyte.com/assets/downloads/pcn---plc-stamp-mini-2---introducing-version-004_v1.1-1601374339.pdf)
4. **主機座的單點電流。** 兩板各有 6 個 5 V 輸入接點。以[廣瀨 0.3 A 額定](https://www.hirose.com/en/product/p/CL0684-4033-4-51)初篩，假設主機 2.35 A 即使均分也需每點約 0.392 A。3.3 V 的兩個輸出接點亦有不均流風險。這是條件式預警，沒有量到該電流，也尚無此組合的書面降額依據。見[分流與回流模型](reports/parity/verification/CONTACTS.md)。

## 真正需要向外確認的五組問題


| 對象 | 只需提供相關問題 | 需要拿回來的東西 |
| --- | --- | --- |
| chargebyte 或授權通路 | [M01–M04](reports/parity/vendors/01-module.md) | 交付版本、同步適用性、端口負載、啟動及發送峰值、樣品取得方式 |
| 菲尼克斯台灣或實際線束方 | [H01–H04](reports/parity/vendors/02-harness.md) | CCS1 與 CCS2 各自的孔、槍線及轉接組合，包含識別與負載量測、機構及回讀資料 |
| 裸板製造 | [P01–P04](reports/parity/vendors/03-board.md) | 兩款的製程審查、可供疊構、阻抗承諾與試片測試、填孔電鍍和印刷規則 |
| PCBA 組裝及代購 | [A01–A04](reports/parity/vendors/04-assembly.md) | 首件檢驗、通孔配合、實際採購料號與替代差異、模組回焊與追溯條件 |
| [台廣電子／廣瀨](https://www.hirose.com/tw/about/)或主機原廠 | [C01–C04](reports/parity/vendors/05-host.md) | 接點額定、配對溫升、允許峰值、阻值差異及首件量測依據 |

可請同一 PCBA 窗口協調 P 與 A 兩組。 · [20 題回覆表](reports/parity/vendors/vendor-reply.csv)。板廠能否生產和整機能否正常工作須分別確認。供應商回覆後，內部仍需依實際資料重算、完成獨立審查及版次凍結。取得低壓樣板後，才驗證實際開機、溫升、掉電、PLC、導引和線束。SECC 仍只保留兩路未接負載的低壓介面。本輪不含接車、接樁、接觸器控制、高壓、實際扣款或量產驗收。

## 專案進度

[HotWire 的 PR #1](https://github.com/sickcell6000/HotWire/pull/1)保留低壓工程進度。[本次文件變更](https://github.com/sickcell6000/HotWire/commit/6249d6a6654f0bbd666e6441c5b6e37545fcc90b)只觸及 `docs/pilot-b1-progress.md`。提交時 PR 尚未合併，主分支未改，未附本機設計、程式、資料包或生產檔案。

## 重跑與修改

- 想看過程，開啟 [Pilot-Parity.html](reports/parity/Pilot-Parity.html) 與 [Pilot-Sampling.html](output/Pilot-Sampling.html)。頁面自帶資料，無需連網。
- 使用 Windows，解壓縮 Windows x64 工程包後，在該資料夾的 PowerShell 執行下方命令。這是未簽章本機工具。既有目錄不會覆寫。

```powershell
.\parity-check.exe --full ".\本次結果 01"
.\sampling-check.exe ".\時序報告 01"
Get-FileHash ".\本次結果 01\SHA256SUMS", ".\時序報告 01\SHA256SUMS" -Algorithm SHA256
```

- 從 Rust 工作區修改時，先看[會話主邏輯](model/src/bench/session/compat.rs)、[回覆和模擬讀值](model/src/bench/session/compat/demo.rs)與[測試](model/src/bench/session/compat/regressions.rs)。壓縮檔保留三個離線套件，排除裝置韌體。首次建置需取得固定版本的相依套件，之後可離線執行。

```sh
cargo test --locked --offline --release -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench -- --include-ignored --skip sampled_grid --skip qualified_grid --skip delivery_edges --skip delivery_full
cargo run --locked --offline --release -p pilot-b1-model --bin parity-check -- --full report-01
cargo run --locked --offline --release -p pilot-b1-model --bin sampling-check -- sampling-01
```

`sampling-check` 重跑兩套短時序，使用已固定的取樣時間。四項耗時較長的迴歸可依原始碼包的 README 分開執行。`parity-check` 不帶 `--full` 仍重算基準、非零讀值變化及靜態更新模型，時序頁改讀已驗證表格。兩支程式都不會重跑 ngspice、KiCad、上游對照、C 解碼器或虛擬機。這些是開發端另行核對的結果。Windows 工程包、可攜原始碼、電源補充包、詢價資料、五頁表單與兩份證據清單的[校驗值](output/Pilot-Parity.sha256)從本目錄核對。SHA-256 只能確認內容一致性。

另可開啟[電源互動圖](output/Pilot-Power.html)檢視分段電壓與接點假設。需要自行驗算電源，可解壓電源補充包後依[Rust 重跑說明](verify/power/README.md)執行。原廠模型不隨包分發。

[完整驗證紀錄](reports/parity/verification/README.md)　·　[電源與溫度](reports/parity/verification/POWER.md)　·　[線束與製造審查](reports/parity/verification/BOARD.md)　·　[歷史對照](NORMAL.md)

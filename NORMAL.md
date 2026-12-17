# Pilot B1　正常直流充電的 Rust 離線驗證

**2026-12-15　工程審查中，暫緩打樣。** Rust 車樁配對在兩套協定下都能從待機走到充電、停充及解除連線。可在本機重跑，尚無實體板、充電槍、車輛或電能傳輸的驗收紀錄。

[開啟車樁通訊紀錄](reports/normal/Pilot-Normal.html)　·　[三頁摘要](output/pdf/Pilot-Normal.pdf)　·　[逐項打樣審查表](reports/normal/verification/review.csv)

## 如何看一輪完整充電

1. 開啟互動紀錄，預設顯示 40% 到 80% 的長測試。切換 DIN 70121 或 ISO 15118-2，從「通訊順序」選取任一階段，查看兩端的訊息數與當時狀態。
2. 在「電量與 SOC」輸入輪次或拖動滑桿。每一輪的原始電表結果都保留在檔內。改看「電流」可比較需求、回報及樁端上限。曲線抽點繪製，變化點前後兩筆均保留。
3. 切換「樁端降流」，第 3 輪的上限下降，車端在收到回覆後調整下一輪的要求。改選「示範電池」可以看到加速 SOC 與電表累積電量的差別。
4. 「pyPLC 比對」說明上游車端的判斷順序。「打樣檢查」列出板廠、模組供應商及工程端仍需確認的項目。

### 能實際重跑的範圍

Windows x64 解壓縮到可寫入的位置，直接執行 `normal-check.exe`。預設在工作目錄新建 `pilot-normal-<時間戳>`，開啟其中的 `Pilot-Normal.html` 即可。程式沒有安裝步驟，不需要 Python、瀏覽器伺服器、網路或硬體。這是本機未簽章的工程工具。若使用 PowerShell，可自行指定一個尚不存在的輸出目錄。

```powershell
.\normal-check.exe .\run-001
```

只接受一個新目錄名稱，父目錄需已存在。結束碼 0 代表這一輪模型斷言和檔案寫入成功。完成時會最後寫入 `SHA256SUMS`。重跑請換新目錄，避免混用前後結果。

## 三層證據

| 檢查 | 這次實際比對 | 能支持的結論 |
| --- | --- | --- |
| 上游 Python 判斷與 Rust 移植 | 11 個情境、930 次已處理的往返，外加 171 筆數值時間點、連線層級及逾時界線 | 取出的條件分支、輪詢、時間與數值相符。沒有啟動整套 Python 程式 |
| Rust 雙端配對 | 每套協定 27 個情境，5 種處理時間共 270 測次 | 在固定、封閉的虛擬環境中符合每個情境的預期結局，含正常拒絕或保護性結束 |
| 獨立格式及算術檢查 | 額外以 EVerest libcbv2g 重編碼 588,474 份送達的 EXI 文件。標準時間的 61,036 筆電表資料另做十進位積分 | 每份文件完整讀完並逐位元組一致，每筆表值一致。這項檢查無法證明實體通道或第三方互通性 |

對照基準為 [uhi22/pyPLC @ b94eac9](https://github.com/uhi22/pyPLC/tree/b94eac949cf80cbb359a5b02eb33b30b16479c9e)。未取得使用者自行修改的 Python 版本。應用模擬器全程使用 Rust，包含兩端狀態機、虛擬環境、測試判定與匯出。HTML 以本機 JavaScript 繪圖。Python、C 參考實作、ngspice、KiCad、瀏覽器檢查各自只用於額外驗證。

### 功能落點與差異

| 一般充電功能 | Rust 實作 | 覆蓋與限制 |
| --- | --- | --- |
| 待機、導引狀態、連線壽命 | [連線管理](model/src/bench/connection.rs)、[低壓條件](model/src/bench/fixtures.rs) | 各層計時與重複進出。PP 僅作在位條件。CP 使用既有 SPICE 檢查點 |
| 配對、探索、建立通道 | [封閉配對](model/src/bench/link.rs)、[記憶體網路](model/src/bench/network.rs) | 合成單對 SLAC 狀態交換、SDP、IPv6、UDP、TCP。無網卡或真實調變解調器 |
| 協定協商 | [固定清單選擇](model/src/bench/negotiation.rs)、[雙端會話](model/src/bench/session.rs) | 完整會話一次提供一種協定。另有 12 個協定選擇檢查，包括雙清單的順序與 2 個無共同協定案例 |
| 建立會話、服務探索、選擇外部付款及授權 | [編解碼](model/src/bench/messages.rs)、[數值核對](model/src/bench/ledger.rs) | 檢查所選服務、模擬外部授權 EIM、等待、拒絕與逾時。無帳單或實際支付 |
| 參數、鎖定、電纜檢查、預充與供電開始 | [虛擬電路與電池](model/src/bench/hardware.rs)、[等待判斷](model/src/bench/policy.rs) | 未達就緒條件即停留或結束，模擬回讀不證明實際觸點或絕緣狀態 |
| 電流要求、回報、限流、逐步降流與電量目標 | [逐輪核對](model/src/bench/ledger.rs)、[時序](model/src/bench/cadence.rs) | 核對單位、SOC、限制值與累計能量。固定電池模型沒有化學或熱模型 |
| 停止、熔接檢查、結束會話及釋放 | [車端會話及收尾](model/src/bench/session.rs)、[樁端工作執行緒](model/src/bench/worker.rs)、[完成條件](model/src/bench/audit.rs) | 車端停止、目標達成及保護收尾分開。樁端提出停止的處理有已知差異 |
| pyPLC 工作週期和判斷 | [Rust 上游行為模型](model/src/bench/upstream.rs)、[數值基準](model/tests/vectors/) | 30 ms 一個時間步。只傳抽象動作與數值，能保留上游的等待、回讀及收尾習慣 |

編解碼配對採用 Rust [Donar 固定版本](https://github.com/SiebrenW/Donar/tree/701f464e65bb2b5419ed9ab81e779fc140a309b8)、smoltcp 0.14.0 及 iso15118 0.10.0。EVCC 主執行緒和 SECC 私有工作執行緒各自維護應用狀態，透過記憶體網路傳送 V2GTP 和 EXI。兩端共用虛擬時鐘及物理量模型。這次以 DIN 70121 為 pyPLC 車端基準，ISO 15118-2 的一般直流流程是擴充項目。未驗證 AC、ISO 15118-20、TLS、憑證式 Plug & Charge、雙向供電、營運後台或任何對外設備操作。


### 上游對照的判讀

- [車端狀態機](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L361-L615)的授權、參數、電纜檢查分別在最後允許的第 120、60、61 次輪詢仍能完成，持續等待則進入另一路收尾。[工作週期](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/pyPlcWorker.py#L79-L92)中硬體模擬會先於應用層執行。對照模型已保留第一筆電流回覆仍讀到前一週期 0 A，以及轉入保護收尾後再過一個週期才改變虛擬導引狀態的行為。
- [樁端停止](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L392-L401)是已確認的差異。[車端判斷](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L118-L124)及[停止決策](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L682-L705)讓上游行為模型在這個情境進入保護收尾，沒有收到 SessionStop 回覆。Rust 編解碼配對會繼續完成停止供電、熔接檢查及 SessionStop。兩條路徑都留作回歸案例。未把前者算成正常結束。
- [逐階段比較](reports/normal/stage-comparison.csv)取 10 種可對應的情境，DIN 和 ISO 各比一次。先合併連續同類請求，再核對先後。18 組順序相同，2 組是上述差異。第 11 個上游情境只檢查最後允許的重試機會。這項比較不代表每個欄位、輪詢次數或時序都等同上游。
- [上游示範電池](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L622-L631)從 20% 起算，模擬命令有效期間每 30 ms 增加 0.5 個百分點。觀察到至少 98% 即要求停止。對照模型在 98.5% 做出決定，標準處理時間的編解碼配對在 99% 做出決定。後者 46 次回覆、8.014 秒，電表只累積 3.049 Wh。兩者都沒有把加速百分比當成真實電能。
- 時序採固定假設。上游行為模型來回各一個虛擬週期，量測亂數取零。[上游樁端程式](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L235-L242)讀取停充回覆前的等候時間，[設定範本](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/doc/pyPlc.ini.template)沒有指定該值。這裡假設 1 秒並向上取整至 34 個週期，沒有把它當成所有裝置的預設值。
- 上游先進入 CP C 再等待鎖定，編解碼模型先等虛擬鎖定確認。上游示範設定的需求電壓為 270 V，配對示範模型限制在 230 V。兩套的預充就緒條件不同。此次測試在每輪兩端合計 14 ms 的設定發現配對模型可能過早視為就緒，已改為兩端共同檢查最後一筆穩定狀態，並加上回歸測試。這是虛擬模型修正，無法直接指定實體設備門檻。

### 逐輪對照資料的來源

[上游判斷資料](model/tests/vectors/decisions-b94eac9.json)保留計算後的 11 組輸出。驗證時只取固定版本車端第 230 至 811 行中正常路徑的狀態轉換、計數、等待及停止判斷。訊息收發和裝置動作以固定的就緒、時鐘、數值及狀態標記替代，並依情境提供受控的樁端回報。先跑電池、電壓及電纜時鐘，再處理應用決策。僅統計已由車端處理的請求與回覆。沒有收錄實體訊息、識別值、原始封包或設備輸入。

每列依序為階段、請求時間、樁端回覆時間、車端處理時間、處理決定、公布的半百分點數、回報的十分之一伏特及十分之一安培。時間單位為 ms，空值代表該步驟沒有這個欄位。Rust 同時比對每筆、狀態動作順序、最後電量和總時間。[原始計算取樣](model/tests/vectors/pyplc-b94eac9.csv)另由 [hardwareInterface](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/hardwareInterface.py#L454-L500) 的示範、授權、電池運算與 [cableChecker](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/cableChecker.py#L65-L74) 的純計時片段取得。[連線與逾時數值](model/tests/vectors/worker-b94eac9.json)取自 [connMgr](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/connMgr.py#L63-L141) 和[計時判斷](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmPev.py#L186-L203)。

## 離線結果

[54 組標準時間摘要](reports/normal/sessions.csv)中，28 組正常結束，26 組如預期被阻擋或中止。兩套協定各 14 組正常、13 組受控結束。所有測次結束時，模型的輸出關閉並回到 CP A。輸出旗標無法證明實體接點狀態。依時序分組的 [270 測次](reports/normal/schedules.csv)已包含標準時間的 54 組，共有 283,066 次電流回覆。

| 長測試的雙端處理時間 | 每套協定的電流回覆 | 虛擬歷時 | 累計電量 |
| --- | ---: | ---: | ---: |
| 2 ms | 31,375 | 53 分 21.54 秒 | 16,000.133 Wh |
| 6 ms | 30,191 | 53 分 21.60 秒 | 16,000.079 Wh |
| 14 ms | 28,073 | 53 分 21.81 秒 | 16,000.391 Wh |
| 36 ms | 23,532 | 53 分 22.19 秒 | 16,000.349 Wh |
| 變動 | 26,818 | 53 分 21.84 秒 | 16,000.110 Wh |

在 40 kWh 虛擬電池上，40% 到 80% 要增加 16 kWh。標準處理時間的長測試每套協定共 60,414 份應用訊息，虛擬時間 3,201,602 ms。第一筆達標回覆觸發停止，因此比目標多 0.079 Wh。表中的處理時間只包含兩端虛擬運算，電流迴圈另有 100 ms 輪詢時間。這些時間沒有量測 PLC、作業系統或線材的實際延遲。

### 電量與協定交叉檢查

- 虛擬電池在每次時間前進時積分。Rust 另以接收端解碼數值和樁端做出決定的時間切分區間，使用獨立整數累加器核對。標準時間的 [61,036 筆電表資料](reports/normal/meter.csv)再以十進位算法按瓦特和秒重算，僅在輸出 mWh 時四捨五入。60,944 筆依電量檢查 SOC，92 筆依示範時鐘檢查。[分組結果](reports/normal/verification/verified-meter.csv)保留無回覆案例，沒有補造讀值。
- 一般電池的初始能量由容量乘目標百分比後扣除要求電量還原。接近目標的案例可能從 79.9% 或 79.975% 開始，通訊欄位僅傳整數百分比。電流回覆等候逾時的案例雖未收到讀值，標準時間下的模型電表仍累計 371 mWh。
- 另一套 Rust 解碼器檢查標準時間下的 63,389 份協定協商或 ISO 15118-2 文件。另以測試限定的 [EVerest libcbv2g](https://github.com/EVerest/libcbv2g/tree/e837e14d24683f47dca77ac292cdb98d9436de36) 在 Linux x86-64 比對 5 組處理時間的全部 588,474 份 EXI 文件，涵蓋協商、DIN 和 ISO。送達的重複輪詢分開計數，不計未送達回覆、SLAC、SDP、TCP 標頭。[每組獨立計數](reports/normal/verification/exi-compare.csv)和 Rust 匯出相符。
- [486 組設備與分段條件](reports/normal/equipment.csv)涵蓋兩套協定及各三種電池電壓、車端上限、樁端上限、初始 SOC、記憶體讀取長度。另對 [52 組重新建立的配對](reports/normal/new-pairs.csv)核對冷啟動摘要。重新建立模擬器不等於同一片實板反覆拔插或重開機。


## 打樣前還差什麼

**建議先做電路與可製造性審查，暫不發行打樣檔。** 現階段最有價值的工作是取得 PLC 模組供應商的書面條件、板廠的疊構與公差、線束對接資料。這三項都可能改變板圖。下列是本版的工程建議，正式的放行條件由負責工程師核定。

| 優先項目 | 現有證據 | 低壓工程樣板發行前建議取得 |
| --- | --- | --- |
| 板上 PLC | 兩板已有不同角色的候選模組，軟體只模擬協定。供應商文件的同步說明仍需套用到實際版本 | 確認 PEV 和 EVSE 角色、料號、韌體、交期及 SECC 的直流使用情境。請供應商書面確認同步條件及是否需外部參考。[模組資料表 §12.2](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) |
| USB-C 供電及溫升 | 每片的設計假設為 USB-C PD 9 V／3 A。每板三個工作點在預算內，重載與高線損兩個壓力條件超出預算。普通 5 V 電源不符合此版假設 | 限定支援電源、線材及最大負載。確認啟動浪湧、負載瞬態、欠壓恢復與熱預算。現有[直流試算](reports/circuits/power.csv)和[啟動電容估算](reports/circuits/ramp-screen.csv)未包含完整電源協商及動態模型 |
| CP、PP 與可換線束 | 24 個 CP 低壓模型中，12 個符合整組條件，7 個容性壓力條件與 5 個故障條件被擋下。負向量測用固定參考時，對專案下界僅餘 11 mV。參考量測誤差假設為 ±5 mV 時，餘量 340 mV | 定義有效線束負載、實際對接料號、線束識別、鎖定回讀和校準。CCS1／CCS2 各自確認充電孔及槍端。核對[導引條件](reports/circuits/cp-sweep.csv)及[校準估算](reports/circuits/cp-calibration.csv) |
| PCB 與組裝 | KiCad 9.0.9 重跑兩板 ERC、DRC 及圖板一致性，均為 0 違規、0 未連接。USB 差分名義值 90.0994 Ω，公差掃描 79.2122 至 101.7668 Ω。16 個角落有 4 個超出專案 90 Ω ±10% 條件 | 板廠書面確認疊構、阻抗及加工能力，組裝廠確認封裝、焊盤、鋼網、料表與插拔空間。名義 STEP 模型仍有 [EVCC 2 件](reports/EVCC/step-check.json)、[SECC 5 件](reports/SECC/step-check.json)通孔端子待實際配合確認。[USB 試算](reports/usb-screen.csv) |
| 軟體與驗收 | Rust 版已跑通受測的離線會話。上游和編解碼配對在樁端停充、預充條件、鎖定順序上有差異。沒有整機映像驗收 | 定案停止與異常收尾預期，規劃低壓測台、版本追蹤、失敗判準、斷電恢復與回復前版，完成獨立電路與安全審查 |

### 模型測次怎麼看

重跑 ngspice 與電路試算後，16 份 [CSV 與專案資料逐位元組一致](reports/normal/verification/circuit-equality.csv)。[線束／導引交叉測試](reports/normal/harness.csv)為 24 個 CP 模型 × 30 個 PP 測點 × 2 套協定。720 組因未判定在位而未啟動配對，360 組由導引條件阻擋，360 組完成固定短會話。PP 僅代表在位判斷，沒有驗證線束額定值、腳位或機構。

[供電條件交叉檢查](reports/normal/power-screen.csv)是兩板各 5 種來源、5 種負載的預算組合，共 625 組。依序分類後 525 組不符合來源假設，64 組超出供電預算，36 組同時符合。這些是刻意選取的計算條件，不代表產品良率、實際失效率或 625 次 USB PD 協商。校準表的 393,216 個數值是 4 種狀態 × 3 種參考假設 × 32,768 個角落，並無這麼多片實物。

### 樣板之後的驗收

- 低壓工程樣板才能確認每片獨立開機、自檢、供電協商、電源實測、溫升、程式更新及回復。ARM64 模擬只檢查應用程式的執行結果，未模擬整台 CM4 的開機、儲存、周邊或實體 PLC。
- 兩片板均應先在隔離的低壓測台驗證。需量測導引波形、校準誤差、真實線束與板上 PLC 互通。SECC 兩路預留訊號保持未接負載。舊雙路繼電器的完整型號與用途未核定，標示 DC 30 V 的接點不能據此用於高壓直流。[OMRON 繼電器使用限制](https://www.ia.omron.com/product/cautions/36/safety_precautions.html)
- 實車、充電設備、高壓或量產使用前，需由有資格的工程團隊獨立驗證保護、隔離、EMC、互通及適用標準。數位通訊與設備安全需分開驗收。[IEC 61851-23](https://webstore.iec.ch/en/publication/32973) 與 [IEC 61851-24](https://webstore.iec.ch/en/publication/32582)

## 程式與重跑方式

從含有 `Cargo.lock` 的 `pilot-b1` 工作目錄執行。下列命令使用已快取的 Rust 相依套件與固定版本，缺少快取時需先在可連網的開發環境取得指定相依。程式執行時不需網路。

```sh
cargo fmt -p pilot-b1-model --check
cargo clippy --locked --offline -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench --all-targets -- -D warnings
cargo test --locked --offline --release -p pilot-b1-model -p pilot-b1-sense -p pilot-b1-bench -- --include-ignored
cargo run --locked --offline --release -p pilot-b1-model --bin normal-check -- run-001
```

[執行入口](model/src/bin/normal-check.rs)產生 10 個 CSV、JSON、單檔 HTML 及 SHA-256 清單。要調整狀態邏輯，從 [上游行為模型](model/src/bench/upstream.rs)、[一般會話](model/src/bench/session.rs)與[回歸案例](model/src/bench/normal_tests.rs)著手。修改後換新目錄再跑。若出現預期之外的差異，應逐項檢查行為，不能直接用新結果覆蓋固定對照值。這套工作流程目前只更新本機模擬器。

[匯出後的 Rust 複核](model/src/bin/normal_check/readback.rs)先從新目錄讀回檔案，檢查 CSV 欄位、JSON、互動頁內嵌資料、每組結果與檔案雜湊，再寫出完成清單。另用功率階躍的時間和變化量重算電表。以初始功率為零的模型來說，時間 t 的累計電量等於當下功率乘 t，再扣除每次功率變化量乘發生時間的總和。此處使用標準案例雙端各 3 ms 的中點，與執行中用樁端決策時間做的分段積分分開判讀。兩項額外回歸測試涵蓋含逗號的狀態描述和升流、降流、歸零的電量。

[本版校驗值](output/Pilot-Normal.sha256)包括 Windows 壓縮檔、摘要 PDF、本文件及兩份清單。若從 `pilot-b1` 目錄執行 `sha256sum -c output/Pilot-Normal.sha256` 可確認這五個檔案。清單記錄內容一致性，不代表簽章或硬體安全認證。

| 目標 | 本次通過項目 | 證據 |
| --- | ---: | --- |
| Linux x86-64，WSL | 65 | [51 項模型、10 項判讀、2 項匯出、2 項試算](reports/normal/verification/linux-x64.txt) |
| Linux ARM64，QEMU 使用者模式 | 65 | [共用測試結果](reports/normal/verification/linux-arm64-qemu.txt) |
| Windows x86-64，原生執行 | 63 | [共用模型、判讀與匯出測試](reports/normal/verification/windows-x64.txt)，不含另兩項 Linux 試算測試 |

Rust 1.100.1。Linux 目標為 x86_64 和 aarch64 的 musl 執行檔，Windows 為 x86_64-pc-windows-gnu。三次產生的 13 個檔案全部[逐位元組相同](reports/normal/verification/platform-equality.csv)。這三列有共用測試，不加總為獨立情境。一般測試包含平時略過的長測試。[另一次隔離執行](reports/normal/verification/offline.txt)在 Linux 的獨立網路空間中只保留本機迴路，結果仍與上述 13 個檔案完全一致。Windows 工具不含以下額外檢查。

- **外部參考**　於 x86-64 Linux 使用已備妥的 libcbv2g 乾淨原始碼、C 編譯器、ar、git、Rust musl 目標與相依快取。從工作目錄進入 `model` 後執行下列命令。最後一個參數須指向本機已固定版本的原始碼。工具先核對版本、資料結構大小及對齊，再執行測試。[驗證程式](model/tools/check-reference.rs)與[本次輸出](reports/normal/verification/reference.txt)
- **電路試算**　另在含 ngspice 42 的 Linux 環境，從工作目錄用 `cargo run --locked --offline --release -p pilot-b1-bench -- circuits-new` 輸出到獨立目錄。通訊模型讀取編譯時的專案檢查點，新的電路模型需先獨立審查。
- **圖板檢查**　兩板均在副本驗證並核對六個來源檔案雜湊。[EVCC ERC](reports/normal/verification/EVCC-erc.txt)、[EVCC DRC](reports/normal/verification/EVCC-drc.txt)、[SECC ERC](reports/normal/verification/SECC-erc.txt)、[SECC DRC](reports/normal/verification/SECC-drc.txt)。規則通過無法證明零件、供電或機構能實際運作。

```sh
cd model
rustc --edition=2021 --target x86_64-unknown-linux-musl -C linker=rust-lld tools/check-reference.rs -o check-reference
./check-reference /path/to/pinned/libcbv2g
```

報告中的「基準版」表示 2026-12-15 另行完成的外部檢查。本機工具會核對測次摘要的雜湊，不會自動重跑 C 參考實作、電路試算或 CAD 檢查。更新任何相關程式後，仍需另行重驗。

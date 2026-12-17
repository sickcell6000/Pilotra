# Pilot B1　如何判讀及覆查

[判定與軟體入口](../../../PARITY.md) · [取樣與更新](TIMING.md) · [電源](POWER.md) · [接點](CONTACTS.md) · [冷啟動](REGULATOR.md) · [PLC、CP／PP、PCB](BOARD.md) · [14 項追蹤](decision-register.csv)

測試版次以[工作區檔案雜湊](model-inputs.sha256)和[板圖及裝配雜湊](hardware-inputs.sha256)固定。測試和下列比較都在本機完成，沒有連結外部設備、支付服務或高壓輸出。檔案雜湊僅用於一致性核對。

## 一　決策從哪裡來

- **車端直接檢查**　固定 [pyPLC b94eac9](https://github.com/uhi22/pyPLC/tree/b94eac949cf80cbb359a5b02eb33b30b16479c9e) 的[六份來源及 Git blob](pyplc-sources.csv)。獨立於 Rust，以隔離測試環境執行 [27 個車端函式](pyplc-handler-functions.csv)，包含 20 個狀態處理函式，以及輪詢、逾時和狀態協助函式。僅載入所需的已檢查函式本體。計時、設備、傳輸和編解碼回呼用固定替身，輸入為語意層的成功或等待結果。沒有執行上游主程式、對外介面或實際支付。
- **樁端與硬體檢查**　第二輪保留車端函式，將模擬授權、線纜檢查和量測計算代入[上游硬體與計時函式](pyplc-observed-functions.csv)。[樁端行號](pyplc-secc.csv)只取一般充電的狀態判斷，回傳本機觀察值。這一輪最前段協定協商、會話、服務及付款選擇的上游回覆先以固定成功標記表示，另以下面的獨立檢查複核。車端等待授權、參數和線纜等情境的就緒輪次由測試給定。第三輪以 ISO 授權名稱及充電進度欄位替代 DIN 的選擇，停止回覆明訂 1 秒。這三輪共用相同的情境，不能視為三個不同設備。
- **共同時鐘**　30 ms 一步。標準組每向一個節拍。設定上承接[範本](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/doc/pyPlc.ini.template)的模擬 SOC、車端按樁端回覆判斷預充與 270 V 充電目標，所有實體 I/O、燈泡示範及外部後端均不啟用。對照測試明確代入虛擬時間。缺欄、空白與合法時間分開測試，見[設定結果](pyplc-settings.csv)。上游要求退出的情況由本機測試替身記錄。
- **Rust 的實際交流**　[兩端會話](../../../model/src/bench/session/compat.rs)使用固定的 [Donar 修訂版](https://github.com/SiebrenW/Donar/tree/701f464e65bb2b5419ed9ab81e779fc140a309b8)、本機記憶體網路及 Rust 的後段狀態處理。車端、樁端與回覆觀察器分開演進，對照表只用於驗證。第三方解碼和邏輯對照均沒有成為 Windows 模擬器的 Python 或 C 執行相依。
- **相容性邊界**　這是常規直流的選定行為。上游 DIN 車端與延伸的 ISO 15118-2 用同一受測策略。只比對視窗內的事件、時間、數值和結果，未證明所有選項、時序、實體量測、整套 Python 應用或使用者私有分支相容。加密連線、憑證、支付後端、車輛匯流排、硬體驅動及公共充電互通均不在測試中。

### 樁端從協定協商到選擇外部付款

另外從[同版樁端原始碼](https://github.com/uhi22/pyPLC/blob/b94eac949cf80cbb359a5b02eb33b30b16479c9e/fsmEvse.py#L64-L201)取出前四個處理函式的一般成功分支、狀態切換與計時。以固定的符號輸入代替解碼，回覆只觀察種類及選擇的協定。同時核對抵達時間、下一個狀態、每輪只形成一個回覆、等待時沒有額外回覆及會話開始的虛擬讀值重設。沒有載入完整上游程式，也沒有向外傳送。對照的回程延遲是本組共同測試條件。

[彙整表](station-openings.csv)的 576 列包含四種提案和各自 144 個時序。[附加 Rust 測試](station-start.rs)只接到解壓工作區副本的 compat.rs 末端，比對原清單確認只有該段測試新增，正式套件不含此觀察程式。結果及使用的上游行號見[記錄](station-openings.txt)。

- 單一提案的 288 列各核對 11 個案例。12,672 次 Rust 問答的決策和共同模型時間一致，包含基準逐輪表中的 88 輪。這是既有時序表的開頭四步，不另加測次。
- 另兩種雙協定提案的 288 列只有樁端投影，皆優先選 DIN。只對照[既有 Rust 協定選擇表](../../normal/protocols.csv)中樁端同時支援兩種協定的決策。沒有將這些列說成雙提案完整通訊的驗收。

### 比對欄位與不同假設

[基準向量](../../../model/tests/vectors/decisions-b94eac9.json)為 11 組車端決策。逐輪記錄階段、發問時刻、樁端回覆時刻、車端處理時刻、決策、模擬 SOC 半百分點、回報分伏和分安，最後再比較事件序列、結束 SOC 與應用時間。完整的目標值、編碼百分比和虛擬電量由 Rust 分開核對。[逐輪紀錄](../turns.csv)的時間單位為 ms，空值代表當輪沒有該欄位。

[原始函式觀察摘要](pyplc-observations.csv)及[逐組比對](pyplc-handler-check.csv)總共 3,212 列。每列為單一觀察模式，兩種協定共用。雜湊對應列表 `[turns, actions, end_half_pct, elapsed_ms]` 的緊湊 JSON，可用 [Rust 核對方法](../../../model/src/bench/session/compat/grid.rs)和[波動測試](../../../model/src/bench/session/compat/readings.rs)重驗。

| 觀察組 | 列數 | 方法 |
| --- | ---: | --- |
| measured | 1,584 | 虛擬負載須先到達就緒條件。這裡的 measured 是每拍讀回模型，未使用實測值。與 Rust 兩種協定逐組比對。 |
| ideal | 1,584 | 立即回報可用，作為時間對照。保留原程式所選分支的差異。 |
| 四種非零變化 | 44 | 每組 11 個案例，每向 30 ms。以 64、128、255 除以 256，及循環值 ((77 × tick + 19) mod 256) ÷ 256 取代不固定的亂數。 |

[時序表](../timing.csv)的 1,584 列中，15 列多等 30 ms，對兩協定為 30／3,168 次。[詳細列](extra-feedback.csv)涵蓋五種會進入電流需求的情境。等待讀回時，除上游的預充差值判斷外，模型對閉合確認另有小於 1 V 的穩定條件。這是此測試環境的假設，未制定實機安全門檻。

逐組核對等待與總時間。每個協定各 12 組總歷時增加 30 ms。其中 DriverStop 請求 300 ms、回覆 30 ms 的最終模擬電量由 97.5% 變成 98%。另外 3 組是 Demo、WaitForReady 和 LastReady，各在請求 330 ms、回覆 30 ms 時少用一輪電流需求，抵銷 360 ms 往返後總歷時縮短 330 ms。其餘 1,569 組的時間和觀測摘要與立即回授相同。

- 預充逾期每個協定 144 個時序中，108 個在同一拍先形成重試再發現逾時。Rust 會留下已形成但捨棄的標記，不實際交付這一筆。另 36 個已有回覆在途，處理器沒有採用。計數只比較已處理的問答，未宣稱最後一次送出嘗試也與上游逐位元一致。
- 每協定 144 個車端要求停止案例，108 個由車端要求收尾，36 個是模擬電量先達標或同拍優先。樁端要求停止案例有 123 個走保護收尾、21 個較早達標。兩種協定各有 597 個正常、987 個預期保護結果。Demo 應用時間 14.55–20.49 秒，虛擬積分 2.396–2.741 Wh。
- 停止等待的回歸含 0、1、29、30、31 ms 等非整步值，受測期限在 5,880 ms 仍可完成、5,881 ms 已經超期。這是本組雙向延遲、週期及程式的邊界。所有時間均為模型時間。

## 二　實際編解碼及跨平台

C 對照使用 [EVerest/libcbv2g e837e14](https://github.com/EVerest/libcbv2g/tree/e837e14d24683f47dca77ac292cdb98d9436de36)。[測試程式](../../../model/tools/check-reference.rs)先確認已釘選的原始碼、結構大小及對齊，接著[解碼並重新編碼](../../../model/src/bench/reference.rs)，逐筆核對消耗長度和輸出內容。這能發現不同實作對測試文件的編解碼差異，不能取代其他車樁的互通或符合性測試。

| 被核對的集合 | EXI 文件數 | 資料 |
| --- | ---: | --- |
| 22 個基準 | 3,720 | 逐列核對 |
| 3,168 個時序 | 430,076 | 逐列核對，包含 72 組未採用的在途問答 |
| 88 個非零變化 | 14,880 | 每份文件核對，紀錄只保留合計 |
| 270 個原有策略對照 | 588,474 | 逐列核對 |

[獨立測試輸出](reference.txt) · [計數交叉核對](exi-counts.csv)。文件可重複出現，各列不相加為獨立樣本。

| 目標 | 通過測試 | 附件 |
| --- | ---: | --- |
| WSL Linux x86-64 musl | 89 | [8 項試算、64 項模型、7 項命令列及 10 項感測](linux-x64.txt) |
| Linux ARM64 musl，QEMU 使用者模式 | 89 | [相同的測試](linux-arm64-qemu.txt) |
| Windows x86-64 原生 | 81 | [模型、命令列及感測](windows-x64.txt)，未含另 8 項 Linux 試算 |

- [這次的兩組程式](observer/platforms.csv)共 13 份輸出在三平台逐位元組一致。上表略過四個長時間矩陣測試，另列於[取樣時序](TIMING.md)。[上版平台比較](platform-equality.csv)在 Linux x64、Linux ARM64 和 Windows x64 的完整重跑核對全部九個檔案，並比對 Linux x64 及 Windows 快速模式。另見[僅有本機迴路的 Linux 測試](offline.txt)及[Windows 在既有路徑與錯誤參數下的結果](target-windows.txt)。
- [頁面資料驗證](view.txt)以 Node 執行[介面邏輯測試](check-view.cjs)。檢查內嵌 JSON、五個頁面、22 個情境、1,860 個逐輪位置、四種圖寬、1,584 格時序以及 155 種 CP 選擇中的 1,085 條數值。台灣窗口頁另做[選擇、複製與匯出測試](check-vendors.cjs)，配對、取樣、電源與台灣四份頁面都採 DOM 替身，沒有完成真實瀏覽器版面、剪貼簿或觸控驗收。
- [Windows 解壓後重跑](package-windows.txt)涵蓋含空格的中文路徑、完整與快速模式及取樣等待。[Rust 原始碼解壓後重跑](package-source.csv)共核對 46 個檔案，含 9 份雙端結果、4 份取樣結果、16 份原有電路、10 份電源、4 份感測、2 份 CP 及 1 份 USB 試算，全部一致。[建置和測試摘要](package-checks.txt)含格式、Clippy、89 個工作區測試與另列的阻抗及時間換算測試。兩套原始程式使用 Rust 1.100.1。圖表另含本機 JavaScript，渲染程式不參與充電決策。
- [舊版結果](baseline-normal.csv)仍能重現原 13 個檔案，[原電路試算](baseline-circuits.csv)仍能重現 16 個 CSV。舊版保留的 58 項原始碼指紋中，9 個檔案已改動。[歷史輸入備存](previous-sources.zip)保有這 9 份原內容及舊清單，已在隔離目錄核對。[逐項對照](previous-inputs.csv)列出舊指紋對應的內容。現行原始碼請使用[新清單](model-inputs.sha256)，不要把備存覆蓋回工作目錄。另備[加入取樣前的三份測試差異與來源對照](history/README.md)。

## 三　開機與版本回復

[更新模型](../../../model/src/bench/boot.rs)只處理記憶體中的 96 位元組測試資料，包含雙份狀態標記。它不讀寫儲存裝置，也不部署程式。

- [1,552 個斷點](../power-cuts.csv)覆蓋兩個角色、A→B 與 B→A、資料／待測／試用／確認四階段，各階段分別保留寫入前 0–96 位元組。另檢查 6,144 個資料位元、9,216 個標記位元的個別改變及 24 個角色錯置。雜湊僅檢查意外損壞。
- 512 個靜態條件組合涵蓋角色、線束、供電、監督、服務及預留負載未接等狀態。4 組符合，508 組維持等待。這是模型判定，並未量測晶片或實際 I/O。
- [虛擬機紀錄](guest-boot.csv)和[開機摘要](guest-boot.txt)是另一組測試。十次獨立的 QEMU ARM64 virt 冷啟動，Cortex-A72 雙核心、768 MiB、Linux 6.12.117+deb13-arm64，只有 RAM 的測試系統。沒有外部網卡或磁碟。由簡化選版程式核對角色與內容後，成功者執行完整本機配對基準及檔案核對。每台客體都在機內模擬兩端，並未讓兩台客體互連。
- 兩個角色的新版本皆選 B。資料中斷或前次試用未確認的四次都選 A。角色不符兩次和 A、B 皆不完整的兩次都未啟動應用。B 執行 parity-check 快速模式，A 執行當次建置的 normal-check 對照程式。[受測物雜湊](guest-objects.csv)及 CSV 內封裝雜湊可供追溯。A 並非既有量產系統映像。

上述兩組更新試驗使用不同模型。沒有把 1,552 個中斷點全送進 QEMU，亦未模擬 CM4 專屬開機韌體、eMMC 寫入順序、更新簽章、看門狗、失電重啟或網路介面。這些是後續系統工程與實板驗收工作。

另以兩份虛擬磁碟做[十二次跨開機讀回測試](TIMING.md)。這組會在三個指定同步點強制中斷虛擬機，並從同一份磁碟繼續檢查，與前述兩組的範圍不同。已讀回的程式及自測報告見[逐檔記錄](observer/reboot-files.csv)。

## 四　觀測程式到 Rust 讀值

[測試輸入指紋](observer-inputs.sha256)包含既有觀測映像、波形、感測程式及驗證器。用 [rp2040js](https://github.com/wokwi/rp2040js) 1.4.3 在隔離環境從映像的重設向量執行，時脈模型為 125 MHz。使用模擬器專案的 [ROM 表格](https://github.com/wokwi/rp2040js/blob/main/demo/bootrom.ts)，另在[治具](../../../verify/pico/fixture.cjs)核對表格的 SHA-256。未重建映像來證明它與目錄中的源碼一一對應。沒有測試實際 ROM、USB 開機、時脈建立或硬體腳位電氣特性。

- **修正主機驗證器。** 原斷言將模擬器的非零列舉都看成輸出高電位，因而在重設的輸入下拉狀態出現[誤報](observer/diagnostic.txt)。新[檢查器](../../../verify/pico/passive-check.cjs)確認啟動時為輸入下拉，再於第一份回報前成為低電位。逐指令及腳位事件檢查四個觀察點，高電位、浮接、未知值或已到低電位又回到輸入都不通過。[四項驗證器測試](observer/assertion.txt)通過。沒有修改既有映像或放寬門檻。
- **兩個角色各四例。** 把[模型標稱波形](../../circuits/wave-nominal.csv)的固定片段重複供給虛擬感測器。每例留 20、70、120、170 ms 的四筆回報。[八組監看](observer/passive-check.csv)合計 120,812,106 條模擬指令，四個觀察點在測試區間都沒觀察到主動高電位。[兩次結果](observer/repetition.csv)及先前診斷的量測內容相同。量測原始位元組只在暫存目錄交叉核對。
- **解碼與判讀。** [Rust 讀回程式](../../../verify/pico/check-observations.rs)經由[正式感測程式的 Decoder 及 Monitor](../../../sense/src/observation.rs)核對[32 筆回報](observer/observation.csv)的校驗、時間、順序、角色、線束及量測，無解碼失敗。[判讀表](observer/recap.csv)有 12 筆起始、8 筆有效觀察、4 筆無線束、8 筆角色不符。未給校準值的平行檢查均未進入有效觀察。兩個範例的 CP 分別為 B 和 C，車端 PP 分別為卡扣未按與 680 Ω，樁端不作車端電阻分類。Open 同時取消線束識別及脈波。
- **以候選線材資料交叉核對。** 額外將[30 個 PP 電路解](sense/pp-inlets.csv)的板端電壓換算至模擬 ADC，保留固定的 CP、鎖定及就緒條件，只更動 PP 及供電讀值。這裡連 PP 開路也刻意維持其餘狀態，僅測判讀。[逐例監看](observer/pp-passive-check.csv)及[重複檢查](observer/pp-repetition.csv)各 30 列，每次 120 筆[虛擬回報](observer/pp-observation.csv)。[另一支 Rust 檢查程式](../../../verify/pico/check-pp.rs)在每例後兩筆都核對靜態解、量化及主機狀態。[末筆彙整](observer/pp-recap.csv)30／30 分類符合電路預測，最大電壓偏差 1.052 mV。相對於目標標籤，原假設 15／15 相符，額外編碼僅 6／15 相符。資料含 CCS2 1,500 Ω，和前述 680 Ω 範例分開。這次重播共用原電路解，不能再計為 30 個獨立實驗。
- **模擬器限制。** [執行紀錄](observer/emulator.json)保留 UART0 對偏移 0x48 寫入未實作的警告。[RP2040 資料表第 416、424 頁](https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf#page=416)列為 UARTDMACR。現有[觀測源碼](../../../pico/src/main.rs)使用阻塞寫入。此處只驗證模擬器回報的位元組，未驗證 DMA、實體傳輸、排程抖動或穩定供電。觀測成功不會啟用任何實體輸出。

### 觀測時間與雙端協調

[取樣與通訊報告](../../../output/Pilot-Sampling.html)可切換固定鎖定與新收到鎖定兩種假設。[時序紀錄](TIMING.md)列出模擬回報時間、軟體等待、保護收尾及獨立覆核方式。[取樣頁面檢查](check-sampling.cjs)與[結果](sampling-view.txt)只驗證資料、選擇及畫面輸出邏輯。

## 五　新增的電源與機構複核

- [主機接點](CONTACTS.md)將 5 V、3.3 V 及 51 個接地接點分開檢查。補充 [CM4 投影與組裝資料](occ/under-host.csv)、[過孔及裝配高度限制](BOARD.md)和[接點溫升詢證](../vendors/05-host.md)。沒有調整原始 CAD 或放行生產。
- [調節器與啟動判讀](REGULATOR.md)保留 33 組切換模型和 15 個前期試算的狀態。原廠模型另行取得。[重建紀錄](regulator/regeneration.txt)核對全部 33 個輸入與選項，另重新求解 a3 並逐位元比較 Rust 摘要。八組冷啟動以原始時間點核對[81 段回落](regulator/dips.csv)。[負載和接點合併](regulator/cross.csv)的 432 列有 26 列為負。條件有重疊，不能把通過數當作可靠度。
- 電源 Rust 補充包包含[重算說明](../../../verify/power/README.md)。單獨解壓後[14 個額外 Rust 測試](package-power.txt)通過，重算 5 V、3.3 V、穩態端點和電壓餘裕的四份表與基準相同。這批測試未計入主工作區的 89 個測試。
- [電源圖表](../../../output/Pilot-Power.html)另有[資料及選單檢查](check-power.cjs)，[結果](power-view.txt)列出 8 個冷啟動、2 種時間範圍、18 組負載、432 個預算、4 組分流。展示的 14,640 段不含額外求解器對照和 TI 參考案例。台灣頁另核對 [12 個窗口及 8 份詢問稿](vendor-view.txt)。兩頁只有資料、標記、CSS 語法及替身 DOM 測試，沒有取得真實瀏覽器畫面或剪貼簿驗收結果。
- [專案追蹤](decision-register.csv)提供 10 個送樣前、3 個取得低壓樣板後和 1 個系統層項目。廠商欄連結到[20 題書面回覆表](../vendors/vendor-reply.csv)。內部驗證不能由報價取代。

## 六　版本與覆查方式

1. 在 `pilot-b1` 工作目錄執行 `sha256sum -c output/Pilot-Parity.sha256`，並以同一路徑為起點檢查 `reports/parity/verification/model-inputs.sha256`、`reports/parity/verification/hardware-inputs.sha256`、`reports/parity/verification/observer-inputs.sha256`、`reports/parity/verification/timing-inputs.sha256` 及 `reports/parity/verification/power-inputs.sha256`。
2. 在 `reports/parity` 執行 `sha256sum -c SHA256SUMS`，再到 `verification` 執行相同命令。前者是執行時報告，後者是另外的開發驗證證據。
3. 若只下載雙端通訊 Rust 包，解壓後由該包頂層的清單與 README 開始。只有根目錄 Cargo.toml 和 Cargo.lock 因排除 pico 成員而不同。保留 86 個共用檔案和所有實際使用的套件版本。
4. 新版若變更協定、類比、元件、板圖或驗收條件，需另存新結果、檢查差異並記錄決定。硬體結論由負責工程師重新核定，舊雜湊不自動延伸到新版。

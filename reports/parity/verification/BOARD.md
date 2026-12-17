# PLC、導引與製程檢查

[五項審查](../../../PARITY.md) · [交易前問題單](../vendors/vendor-reply.csv)

**工程樣板尚未放行。** 設計目標為兩張各自整合 CM4、USB-C PD 與板上 PLC 的低壓控制板。下列結果可供製造性討論。沒有製造工單、成品或充電設備的實測結果。

## 板上 PLC

[零件及網表](board/parts.csv)指向兩個不同角色的候選模組，車端為 PEV 版 I2PLCBMN-ISP-004-T，樁端為 EVSE 版 I2PLCBMN-ISE-004-T。目標是省去拆解消費型數據機的工作。[chargebyte 產品頁](https://chargebyte.com/products/controllers-modules/evse-controllers/plc-stamp-mini-2)及[模組 rev.13 資料表 §§12.2、13、15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf)分別提供產品範圍和訂購碼。

- 兩個候選均為 QCA7005、SPI、-004 版本，文件對應韌體 1.2.5。-T 每盤 20 顆是包裝資訊，仍需確認最低採購量和樣品管道。回焊次數上限為兩次，組裝與返修應合併計算。
- 這組版本沒有板載過零偵測。資料表描述共存需求，通常由樁端取得參考。B1 的純直流使用條件仍待原廠書面確認。不能從 USB-C 的供電檔位推定廠方已支持此模式。
- [變更通知 §3.5](https://chargebyte.com/assets/downloads/pcn---plc-stamp-mini-2---introducing-version-004_v1.1-1601374339.pdf)說明 PEV 與 EVSE 的耦合元件從 4,700 pF 改為 1,000 pF。整個模組的負載涉及其他元件與頻率，不能直接把這個值當成下方的外部電容。[勘誤表](https://chargebyte.com/assets/downloads/errata_plcstampmini2_rev3.pdf)須按交付版次與批次逐條核對。3.3 V 的供電預算還要取得啟動與發送峰值。
- [M01–M04](../vendors/01-module.md)涵蓋上述問題。Rust 的配對流程只能檢查軟體決策，無法量測真實耦合、雜訊、射頻損耗、共存或跨廠牌互通。

## CP 負載與取樣

[固定電路](../../../bench/circuits/pair.cir)由 [Rust 試算程式](../../../bench/src/extended.rs)呼叫 ngspice 42。分成[平均分配](ext/cp-extended.csv) 2,015 組與[六種其他分配](ext/cp-distribution.csv) 12,090 組。總外部負載取 0.2 至 47 nF 的 31 個離散點，車端所佔比例為 1、10、25、50、75、90、99%。每點採 64 種二元組合和一種名義條件。正負電源、驅動等效阻抗、負載、參考電壓、溫度與邊緣條件都有變動。部分因子刻意聯動，例如兩端參考互補，未窮舉每一種可能的製造公差。

| [217 組彙整](ext/cp-summary.csv)的篩選條件 | 符合數／14,105 |
| --- | ---: |
| 電位及 PWM | 12,516 |
| 回復時間 | 9,246 |
| 21–27 µs 取樣區間 | 12,260 |
| 前面三項同時符合 | 8,698 |
| 三項加固定參考、ADC ±4 碼 | 8,298 |
| 三項加參考估測 ±5 mV、ADC ±4 碼 | 8,614 |
| 同上但 ADC ±8 碼 | 8,589 |
| 同上但 ADC ±16 碼 | 8,535 |

**為什麼要問線材的分布**　使用參考估測 ±5 mV 與 ADC ±4 碼時，全七種分配都能通過各自 65 個條件的最高取樣點為 4.25 nF。以 8.5 nF 為例，均分時有 65／65 組通過，採固定參考則為 57／65。若 75% 留在車端，同一總量只有 0／65 組通過。以上是集中電容模型、既定觀察時間與專案判準的結果，**4.25 nF 並非線材規格、允許上限或認證值**。負載數字不應直接換算成線長。

[ADC 讀值誤差](sense/cp-error-grid.csv)另含 3,145,728 組數值角落，與 ngspice 波形測次分開計數。交付前仍需要模組、兩端與實際線束在使用條件下的量測，並以實際校準資料重驗。

## PP 與四套線束

本次以公開的 Phoenix Contact 零件作比較，未指定採購或替代。兩種插座的鎖定機構供電不同，僅保留線束及回讀的審查需求。沒有證明本版能驅動鎖定機構。

| 範例 | 車端充電孔 | 樁端充電槍與電纜 |
| --- | --- | --- |
| CCS1 | [1211606](https://www.phoenixcontact.com/en-us/products/vehicle-charging-inlet-charx-t1hbi12-dc250-20m1-1211606?type=pdf)列 2.7 kΩ、12 V 鎖 | [1105880](https://www.phoenixcontact.com/us/products/1105880/pdf)列 5 m，未按 150 Ω、按下 480 Ω |
| CCS2 | [1211220](https://www.phoenixcontact.com/en-us/products/vehicle-charging-inlet-charx-t2hbi24-dc250-20m2-1211220?type=pdf)列 4.7 kΩ、24 V 鎖 | [1106637](https://www.phoenixcontact.com/en-us/products/dc-charging-cable-ev-t2g4cc-dc40a-50m60esbk11-1106637?type=pdf)列 5 m、1,500 Ω |

[原本的 PP 治具](sense/pp-extended.csv)在 4,128,768 組離散公差條件下符合既定分類。現有模型對 CCS1 已包含本地的 2.7 kΩ 項。下列額外試算只檢查插座編碼是否可能再額外出現一次，不主張實際交付組合一定如此。若編碼與治具表示的是同一負載，應避免重複計算。

[30 組名義試算](sense/pp-inlets.csv)用相同等效電路交叉核對解析模型及 ngspice。原假設 15／15 相符。若另計入插座編碼，15 個條件有 9 個判定無效，分別是兩種未插狀態與 CCS2 插入，各跨三種電源條件。表中的 mismatch 是與期望標籤不符，兩個電路求解方法本身相符。

| 額外編碼的[公差掃描](sense/pp-inlet-grid.csv) | 期望標籤 | 判為無效 | 判為另一有效標籤 |
| --- | ---: | ---: | ---: |
| CCS1 未插 | 0 | 884,736 | 0 |
| CCS1 未按 | 2,644,397 | 9,811 | 0 |
| CCS1 按下 | 1,514,842 | 1,139,366 | 0 |
| CCS2 未插 | 0 | 884,736 | 0 |
| CCS2 插入 | 391,976 | 2,262,232 | 0 |
| 合計 | 4,551,215 | 5,180,881 | 0 |

[虛擬晶片和 Rust 判讀](observer/pp-recap.csv)也重現這 30 個條件。CCS2 1,500 Ω 在原假設的三種供電條件都得到預期標籤，另計插座編碼時三種都判為無效。其餘狀態刻意固定以單獨檢查 PP，方法見[驗證紀錄](README.md)。

9,732,096 組角落並非實物統計。零件阻值是否同時呈現在板端，必須由組合量測判斷。先依 [H01–H04](../vendors/02-harness.md)取得四套交貨件的圖面、識別等效值、負載分布與回讀，再檢查電路假設及判讀。未修改既有判斷門檻，沒有用辨識狀態推算線纜額定能力。

## 板圖和組裝

- **圖板一致性**　KiCad 9.0.9 在副本重跑 ERC、含所有嚴重度的 DRC、完整走線與圖板對照。[EVCC 原理圖](board/EVCC-erc.txt) · [EVCC 板圖](board/EVCC-drc.txt) · [SECC 原理圖](board/SECC-erc.txt) · [SECC 板圖](board/SECC-drc.txt)。兩板按原專案規則均無違規、未接焊盤或封裝錯誤。共比對 1,385 個網表節點、308 個板上封裝、310 個不含後裝 CM4 的裝配位置，兩張 BOM 合計 312 個裝配件。數量差異分別來自一個承載兩只主機座的板圖封裝，以及各一片後裝的主機。
- **機構**　使用 Open CASCADE 對兩張 [STEP 裝配](occ/assembly-study.csv)共 23,851 對元件以包圍盒初篩，對最接近者再做 112 和 143 次精確距離計算。模型間的最小距離為 0.80 mm，未見元件互相穿入。假設每個元件外擴 0.40 mm 時，兩板各有三對需要再確認。[相鄰件](occ/assembly-nearest.csv) · [敏感度](occ/assembly-sensitive.csv)。部分 STEP 僅為外形包絡，未驗證線束、插拔、維修、外殼或實際公差。
- **端子**　另有 [EVCC 兩件、SECC 五件](occ/assembly-terminals.csv)與板材的模型交疊需核對。依[孔徑與型錄比對](board/terminals.csv)，標稱符合圖面，仍不能推定每個成形腳能裝配。以 1 mm 正方形理想截面為例，對角約 1.414 mm，與 1.40 mm 標稱孔值接近。需看成形、倒角、鍍層及公差，未擅自放大孔徑。[Phoenix 1757242](https://www.phoenixcontact.com/en-us/products/pcb-header-mstba-25-2-g-508-1757242) · [1757268](https://www.phoenixcontact.com/us/products/1757268/pdf) · [JST XH](https://www.jst-mfg.com/product/pdf/eng/eXH.pdf)
- **鋼網**　每板兩只 [Hirose DF40](https://www.hirose.com/en/product/p/CL0684-4033-4-51)合計 200 個焊膏開口。以現有開口試算，[最小面積比](board/stencil.csv)在 120 µm 鋼網為 0.6481，100 µm 為 0.7778。[TI 討論的 0.66](https://www.ti.com/lit/an/spraav2a/spraav2a.pdf)作為工藝篩選參考。鋼網厚度、實際開口、錫膏及首件檢驗需由組裝廠依其他封裝共同確認。

## CM4 底部與座子

[原廠機構資料第 14 頁](https://pip-assets.raspberrypi.com/categories/634-raspberry-pi-compute-module-4/documents/RP-008168-DS-4-cm4-datasheet.pdf?disposition=inline#page=14)對 1.5 mm 堆疊的 DF40C-100DS-0.4V 列出 **板下可用淨空為 0 mm**。目前兩張板均無額外元件侵入 CM4 的 40 × 55 mm 投影。此範圍不宜預留給其他零件。原裝配 STEP 側重模組上方包絡，另取原廠資料核對下面的情形。

- [CM4IO 官方 KiCad 檔](https://pip.raspberrypi.com/categories/1210-design-files)在座標轉換後，與兩板每板 200 個主機焊盤的中心、長寬和四個 2.70 mm 非鍍通孔的中心、孔徑均相符。另對照既有 KiCad 輸出的鑽孔、正面阻焊與錫膏資料。每板在投影範圍內只有預期的 204 個阻焊開口及 200 個錫膏開口。其他元件包圍盒距離名義模組邊緣至少 0.795 mm，其他阻焊及錫膏開口包圍盒距離至少 1.075 mm。[逐板核對](occ/under-host.csv)
- 用 Open CASCADE 重新讀取 [CM4 原廠模型](https://www.raspberrypi.com/products/compute-module-4/)，共 2,262 個實體，沿板底向下延伸者有 224 個。去除兩個對插座後，222 個實體的外接盒用於投影比對。依原模型及 1.5 mm 名義間距換算，最小幾何距離約 0.447 mm。若假設有 0.45 mm 的相對高度損失，已有兩處需要實物覆核。[敏感度](occ/stack-sensitivity.csv)僅供找出需檢查的位置。**原廠的 0 mm 可用淨空優先**，不能以這個模型差值允許新增零件。
- EVCC、SECC 分別有 65、66 個過孔焊環包圍盒落入模組投影，每板各一個與底部實體投影相交。這些位置未見正面阻焊開口重疊。絲印外框與定位點共有八段線／弧的包圍盒進入模組投影，與 222 個底部實體的投影未見重疊。未驗證實際阻焊覆蓋、油墨高度、固定柱高度、鎖付形變、模組底面異物或真實版次。
- [來源指紋](occ/stack-inputs.csv)供內部核對。兩套插座間距、端子與焊接檢驗須依實際零件及廠方設備確認，見 [A01–A04](../vendors/04-assembly.md)、[C01–C04](../vendors/05-host.md) 及[接點負載檢查](CONTACTS.md)。本項沒有修改板圖。

## USB 與板廠規則

[兩板的 USB 幾何](board/usb-length.csv)相同。原專案試算中名義 90.0994 Ω，16 個公差角落有 4 個超出 81–99 Ω。[原數據](../../usb-screen.csv)另以[獨立二維場解](../../../bench/tools/impedance.rs)核對，含金屬邊界對齊的網格、真空與載入求解，使用能量與通量交叉檢查。共 108 列包含網格收斂、外邊界及阻焊假設，不等於 108 塊板。比較值以 2 µm 網格、2 mm 邊界尺度為準。

| [阻焊假設](usb/usb-field.csv) | 名義值 | 16 組範圍 | 超出 81–99 Ω |
| --- | ---: | ---: | ---: |
| 無阻焊層 | 96.679 Ω | 84.721–109.918 Ω | 6 |
| 表面隨形 | 91.873 Ω | 80.788–104.071 Ω | 4 |
| 間隙填充 | 88.326 Ω | 77.524–100.324 Ω | 4 |

以 CAD 阻焊厚度 15.24 µm、假設介電常數 3.8 作敏感度比較。結果是截面估算，尚未取得可用疊構、實際介電常數、製程公差、整通道眼圖或板廠 TDR 測值。[P01–P04](../vendors/03-board.md)要求廠方明列可交付的疊構及阻抗條件。

**以台灣廠商為例的製程複核**　對照[耀新硬板公開表](https://www.speedy-circuits.com.tw/capabilities_rigid_cht.php)與 [KiCad 自訂規則](https://docs.kicad.org/9.0/en/pcbnew/pcbnew.html)。這是專案自行解讀的初篩，尚未取得該廠的 DFM 報告。

- [兩板幾何](board/public-spec-geometry.csv)的最小走線寬度 0.162 mm、最小鑽徑 0.20 mm、最小鑽孔中心距 0.80 mm。各有 11 個填孔覆銅要求。0.40 mm 電測接觸間距低於廠商公開標準欄，進階測試可列入詢問。
- [阻焊開口距離](board/mask-spacing.csv)比較 518,593 對同面焊盤包圍盒，對 482 對近鄰再比較內、外近似多邊形。最小間隙約 0.175 mm。異形焊盤僅按方框會得到 0.05 mm 的假性警示，該處按形狀複核約 0.55 mm。此計算只涵蓋現有焊盤開口。
- [可見字線及圖形](board/legend.csv)分開統計。以額外的 `text_thickness` 規則檢查文字，同時將圖形以相同門檻作敏感度分析。6 mil 下 EVCC／SECC 各有 155／197 個文字及 403／528 個圖形偏細。5 mil 下文字均符合，圖形仍有 388／507 個偏細。[四份僅改絲印的暫存副本](board/silkscreen-trials.csv)重開後，兩種門檻均無剩餘字線、間距及連通違規。未修改、輸出或放行正式板圖。實際印刷可讀性及製程仍須確認。

[硬體來源校驗](hardware-inputs.sha256)涵蓋 CAD、裝配表及機構資料。仍缺正式 DFM、零件可取得性、主機與模組版次、實物檢驗和低壓功能驗收。[A01–A04](../vendors/04-assembly.md)為組裝及採購詢證事項。

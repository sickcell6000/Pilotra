# Pilotra

> **Pilotra** is a low-voltage, two-board EV-charging communication platform: **Pilotra EV** (vehicle side, EVCC) and **Pilotra Station** (charger side, SECC), plus **Pilotra Core**, a Rust implementation and offline model of both ends. The current hardware revision is codenamed *Pilot B1*. It grew out of the [HotWire](https://github.com/sickcell6000/HotWire) EV-charging security research. This repo holds the KiCad schematics and PCBs, the Rust code and the verification reports. Work in progress (status: HOLD). Not for fabrication, and never connect it to a real vehicle, charger or high voltage. License: GPL-3.0.
>
> Pilotra 包含車端 **Pilotra EV**（EVCC）、樁端 **Pilotra Station**（SECC）兩片板子，以及 Rust 協定實作與離線模型 **Pilotra Core**。目前硬體版本代號 Pilot B1，以下沿用此代號。進度摘要見 HotWire 的 [docs/pilot-b1-progress.md](https://github.com/sickcell6000/HotWire/blob/main/docs/pilot-b1-progress.md)。未收錄：編譯好的 Windows 執行包、Rust 壓縮包（原始碼已在 `model/`、`bench/` 等目錄）、Pico 韌體 `.uf2` 與台灣廠商窗口和詢價稿。文中提到解壓工程包的步驟，請直接使用本 repo 內的原始碼。

## Pilot B1　雙板通訊控制器

> **2026-12-15　先看這版**　[pyPLC 正常充電與五項打樣審查](PARITY.md) · [逐輪報告](reports/parity/Pilot-Parity.html) · [感測與通訊等待](output/Pilot-Sampling.html) · [取樣覆核](reports/parity/verification/TIMING.md) · [冷啟動與負載圖表](output/Pilot-Power.html)
>
> Rust 離線雙端已重現受測決策。跨平台核對及虛擬機開機結果不代表實板可以投入使用。線束識別、電源裕量、PLC 批次與製程都需進一步確認。**HOLD，暫緩送樣。**

> **歷史對照　一般電池策略與舊版離線測試**　[互動紀錄](reports/normal/Pilot-Normal.html) · [驗證說明及打樣缺口](NORMAL.md) · [摘要 PDF](output/pdf/Pilot-Normal.pdf)
>
> 兩種協定各 27 個情境，五種處理時間共 270 測次。包含預期中止的情境。打樣狀態仍為 **HOLD**。此處僅涵蓋一般直流充電及模擬外部授權。

> **2026-12-15　工程審查中**　[論文與原型的驗證對照](Pilot-B1.html) · [三頁 PDF](output/pdf/Pilot-B1.pdf) · [獨立證據審查](assurance/README.md)
>
> 下列規格和交付定義是設計目標。目前沒有實板、獨立通電開機、整機更新、實體 PLC 互通或車樁實驗的驗收紀錄。尚未完成全套 pyPLC 移植。不要將目錄裡的 CAD、元件候選表、試算或程式草稿視為發行品。兩路預留訊號不得接負載。
>
> B1 與 HotWire 的攻擊程式沒有整合。獨立的文件審查只讀取合成範例，沒有實體設備操作。軟體狀態無法證明扣款已授權或電池側已停止傳輸能量。

**開發中，禁止送製、接車、接樁或上高壓。** 本目錄區別於 A0 低壓實驗板。A0 的 J2／J3 與本設計不互通。B1 的目標是兩片各自內建 Linux、PLC 及導引電路的裝配完成品，出廠即有程式和角色設定。只憑工程圖或數位模擬無法確認成品能工作。

| 項目 | EVCC 車端 | SECC 樁端 |
|---|---|---|
| 主機 | Raspberry Pi CM4，2 GB RAM、16 GB eMMC | 獨立的同型 CM4 |
| 唯一工作電源 | USB-C PD 固定檔 9 V／3 A | USB-C PD 固定檔 9 V／3 A |
| 板上 HomePlug Green PHY | I2PLCBMN-ISP-004-T，PEV 版 | I2PLCBMN-ISE-004-T，EVSE 版 |
| CP／PE | 車端充電孔的訊號線 | 樁端充電槍的訊號線 |
| 可換線束 | CCS1 與 CCS2 充電孔各一套 | CCS1 與 CCS2 固定槍各一套 |
| 控制導引 | 偵測波形及切換車端負載 | 產生及量測雙極性控制導引 |
| 低壓訊號 | 線束識別與回報 | 線束識別與回報，外加兩組獨立常開訊號接點 |

## 交付定義

- 組裝廠應先安裝 CM4，預載系統、Rust 應用、角色及小控制器韌體，核對 PLC 模組角色與唯一位址，再做整機測試。使用者不需拆 TP-Link、外接電腦跑主程式或自行焊接。PLC 模組含原廠韌體和耦合器，主機可更新的應用另行編譯。
- 每片各一條 USB-C 電源線。單獨上電進入待機與自檢。兩端連線、正確線束及必要的周邊回報齊備，才具備測試通訊的條件。一般 5 V USB 供應器無法提供此設計指定的供電合約。
- CP 與 PE 取樣端須相鄰，分別給車端和樁端線束使用。主保護接地、功率線、線圈電源都不通過本板。不得依接頭外觀或線色判斷實際針腳。線束的實體對接件須依充電孔、槍的完整料號核定。
- 依需求，樁端保留兩路低壓訊號。兩路皆預設開路，未核對舊模組型號、電源、觸發極性和上電行為前保持不接。舊板所列 DC 30 V／10 A 不涵蓋充電直流高壓。控制器不承擔高壓切斷、安全互鎖、絕緣監測或接觸器驅動。
- SECC 預留外部設備的低壓同步參考。USB-C 不提供市電相位。供應商須明確確認目標直流場合的同步條件與無外參模式，未確認前僅做實驗室模型驗證。

## 依據

[chargebyte 模組及隔離說明](https://chargebyte.com/products/controllers-modules/evse-controllers/plc-stamp-mini-2) · [模組資料表 §§8–12、15](https://chargebyte.com/assets/downloads/datasheet_plcstampmini2_rev13-2.pdf) · [CP 線束 AN11](https://chargebyte.com/assets/downloads/an11_rev1-1718646332.pdf) · [TI 導引前端 §§2.2.1–3](https://www.ti.com/lit/ug/tidufe6a/tidufe6a.pdf) · [CM4 硬體](https://datasheets.raspberrypi.com/cm4/cm4-datasheet.pdf) · [PD 受電](https://www.infineon.com/assets/row/public/documents/24/49/infineon-cypd3176-24lqxq-datasheet-en.pdf) · [繼電器負載注意事項](https://www.ia.omron.com/product/cautions/36/safety_precautions.html) · [IEC 61851-23](https://webstore.iec.ch/en/publication/32973) · [IEC 61851-24](https://webstore.iec.ch/en/publication/32582)

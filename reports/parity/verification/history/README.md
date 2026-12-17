# 取樣驗證前的對照版本

這裡保留較早的測試依據，供分辨不同工件。日常重跑請直接解壓目前的 Rust 工程包。[驗證索引](../README.md)與[感測時序](../TIMING.md)使用現行結果。

- [加入取樣前的封存包](Pilot-Parity-Rust-before-observations.zip)的 SHA-256 為 `36f66db9b8a0dd58e569785aaae00219752d29d3c59c6ab796236b59d9816a18`。當時的 [80 份工作區輸入](model-inputs.sha256)有 78 份可直接由封存包核對。另兩份為工作區根目錄的 Cargo.toml 和 Cargo.lock，與現行根目錄一致。可攜包排除了 pico 成員，使用自己的兩份 Cargo 檔。
- [變動清單](upgrade.csv)按相對路徑逐一比對，改動 2 份及新增 8 份。現行 88 份輸入見[目前清單](../model-inputs.sha256)。取樣以外的雙端九份結果未變。
- [固定鎖定](sampled.patch)、[新增晚到鎖定](checksample.patch)和[加入主機等待](hoststudy.patch)是三次**各自**從舊封存版本產生的試驗用差異，請勿依次套用。分別在獨立的測試副本還原，所有 Rust 程式逐位元組符合各次試驗。第一份使用 [phase-delay.csv](../observer/phase-delay.csv)，後兩份另使用 [lock-delay.csv](../observer/lock-delay.csv)。試驗副本的資料位置為 `model/src/bench/session/compat`。現行包已將受測向量歸入 `model/tests/vectors`，有獨立的命令列程式。
- 此處的作業系統測試、平台結果與解壓紀錄對應**取樣前**的舊檔。更早的 normal-check 另有 [9 份變動來源](../previous-sources.zip)。配合原工作區 49 份未變動來源，可核對[當時的 58 項指紋](../../../normal/verification/model-inputs.sha256)。無需覆寫工作目錄。

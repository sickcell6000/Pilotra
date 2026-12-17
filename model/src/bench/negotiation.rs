//! Independent SAP-only checks with fixed synthetic offerings. Mirrors the
//! DIN-first SECC choice in fsmEvse.py. The main paired sessions separately
//! negotiate a single schema using the two Rust implementations.
use super::Standard;
use anyhow::{ensure, Context, Result};
use iso15118::{
    app_protocol::{SupportedAppProtocolReq as Req, SupportedAppProtocolRes as Res},
    exi::ExiDocument,
    v2gtp::{self, PayloadType},
};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub offered: Vec<Standard>,
    pub available: Vec<Standard>,
    pub chosen: Option<Standard>,
    pub agreed: bool,
}

fn exchange<T: ExiDocument>(doc: &T) -> Result<T> {
    let kind = PayloadType::ExiEncodedV2gMessage;
    let exi = doc.to_vec()?;
    let mut buffer = vec![0; v2gtp::HEADER_LEN + exi.len()];
    let n = v2gtp::write_frame(kind, &exi, &mut buffer)
        .map_err(|_| anyhow::anyhow!("local offer size"))?;
    let (header, body, tail) =
        v2gtp::split_frame(&buffer[..n], 4096).map_err(|_| anyhow::anyhow!("local offer frame"))?;
    ensure!(header.payload_type == kind && tail.is_empty());
    Ok(T::from_bytes(body)?)
}

pub fn selections() -> Result<Vec<Choice>> {
    use Standard::{Din, Iso2};
    let mut results = Vec::new();
    for offered in [vec![Din], vec![Iso2], vec![Din, Iso2], vec![Iso2, Din]] {
        for available in [vec![Din], vec![Iso2], vec![Din, Iso2]] {
            let candidates = offered.iter().map(|p| p.protocol()).collect::<Vec<_>>();
            let request = Req::advertising(candidates.as_slice());
            let at_station = exchange(&request)?;
            at_station.validate()?;
            let decoded = at_station
                .app_protocols
                .iter()
                .map(|v| at_station.protocol_for_schema_id(v.schema_id))
                .collect::<Option<Vec<_>>>()
                .context("unmapped fixed offer")?;
            ensure!(decoded == candidates, "observed offer order differs");
            // No arbitrary priorities, namespaces or identifiers enter the test.
            let selected = available
                .iter()
                .find_map(|p| at_station.negotiate(p.protocol()));
            let response = selected.map_or_else(Res::reject, Res::accept);
            let at_vehicle = exchange(&response)?;
            at_vehicle.validate()?;
            let chosen = if at_vehicle.response_code.is_ok() {
                let protocol = at_vehicle
                    .schema_id
                    .and_then(|id| request.protocol_for_schema_id(id))
                    .context("no selected schema")?;
                Some(
                    *offered
                        .iter()
                        .find(|p| p.protocol() == protocol)
                        .context("unexpected protocol")?,
                )
            } else {
                None
            };
            let expected = [Din, Iso2]
                .into_iter()
                .find(|p| offered.contains(p) && available.contains(p));
            ensure!(chosen == expected && chosen.is_some() == selected.is_some());
            results.push(Choice {
                offered: offered.clone(),
                available,
                chosen,
                agreed: chosen.is_some(),
            });
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_selection_is_independent_of_the_offered_list_order() {
        let a = selections().unwrap();
        assert_eq!(a.len(), 12);
        assert_eq!(a.iter().filter(|r| r.agreed).count(), 10);
        assert_eq!(
            a.iter().filter(|r| r.chosen == Some(Standard::Din)).count(),
            6
        );
        assert_eq!(
            a.iter()
                .filter(|r| r.chosen == Some(Standard::Iso2))
                .count(),
            4
        );
        assert!(a
            .iter()
            .filter(|r| r.available.len() == 2 && r.offered.len() == 2)
            .all(|r| r.chosen == Some(Standard::Din)));
    }
}

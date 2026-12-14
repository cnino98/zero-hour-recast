//! Preserve sparse native claim pages without changing their in-memory indexing.
use super::{Owners, Row};
use crate::grid::QUERY_PAGE_SIZE;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

pub(super) fn serialize<S: Serializer>(
    layers: &[Vec<Row>],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let pages: Vec<_> = layers
        .iter()
        .map(|rows| {
            rows.iter()
                .map(|row| {
                    row.iter()
                        .map(|page| page.as_ref().map(|page| page.as_slice()))
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    pages.serialize(serializer)
}

pub(super) fn deserialize<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Vec<Row>>, D::Error> {
    let layers = Vec::<Vec<Vec<Option<Vec<Owners>>>>>::deserialize(deserializer)?;
    layers
        .into_iter()
        .map(|rows| {
            rows.into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|page| {
                            page.map(|page| {
                                let page: [Owners; QUERY_PAGE_SIZE] = page
                                    .try_into()
                                    .map_err(|_| D::Error::custom("incorrect claim-page length"))?;
                                Ok(Box::new(page))
                            })
                            .transpose()
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

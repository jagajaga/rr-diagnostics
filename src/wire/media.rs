//! Later L322 network-addressed SUB_MOST candidates. These are electrical
//! MS-CAN routes. See TECHNICAL.md for the evidence and unverified assumptions.
use super::{Bus, CandidateRoute, jlr::Target, survey::Route};

// Request, candidate reply, mnemonic. Only one probe for the two TVM rows.
// Keep ACM first. No downstream requests without its matching VIN.
const MEDIA: [(u32, u32, &str); 11] = [
    (0x727, 0x72f, "ACM"),
    (0x7a4, 0x7ac, "AAM"),
    (0x7d0, 0x7d8, "APIM"),
    (0x7d6, 0x7de, "DABM"),
    (0x7d5, 0x7dd, "DACMC"),
    (0x784, 0x78c, "FEM"),
    (0x771, 0x779, "REM"),
    (0x782, 0x78a, "SRM"),
    (0x781, 0x789, "TEL"),
    (0x707, 0x70f, "TVM"),
    (0x770, 0x778, "CDP"),
];

pub(super) fn media_plan(year: u16) -> Vec<Route> {
    if !(2010..=2012).contains(&year) {
        return Vec::new();
    }
    MEDIA
        .into_iter()
        .map(|(tx, rx, module)| Route {
            bus: Bus::Ms11,
            target: Target(tx, rx),
            module,
        })
        .collect()
}

#[uniffi::export]
pub fn media_routes(year: u16) -> Vec<CandidateRoute> {
    media_plan(year).into_iter().map(Route::candidate).collect()
}

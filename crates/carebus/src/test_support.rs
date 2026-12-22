//! Test-only fixtures shared by the carebus crates' tests.

use serde_json::Value;

use crate::interaction::StartData;

/// The demo records in the shape a tenant backend serves. Test-only: production loads this from the
/// tenant's own database.
pub fn demo_start_data() -> StartData {
    let orders: Vec<Value> = crate::tools::orders()
        .into_iter()
        .filter(|o| o["placed"].as_str().is_some_and(|p| p >= "2026-07-17"))
        .collect();
    let ids: Vec<&str> = orders
        .iter()
        .filter_map(|o| o["order_id"].as_str())
        .collect();
    let payments = crate::tools::payments()
        .into_iter()
        .filter(|p| p["order_id"].as_str().is_some_and(|id| ids.contains(&id)))
        .collect();
    StartData {
        customer: crate::tools::customer(),
        orders,
        payments,
    }
}

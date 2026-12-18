//! `TechnologyBroker`: a purchase at a technology broker, which names the broker's type;
//! `MaterialTrade`: an exchange at a material trader, which names the trader's kind.

use serde::{Deserialize, Serialize};

/// A commander bought (unlocked) something at a technology broker. The only event that
/// says which kind of broker a station has (`BrokerType`).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TechnologyBroker {
    #[serde(rename = "timestamp")]
    pub timestamp: String,
    /// `human`, `guardian`, or a special one (`salvation`, `sirius`, …); see
    /// [`crate::tech_broker::BrokerType`].
    #[serde(rename = "BrokerType")]
    pub broker_type: String,
    #[serde(rename = "MarketID")]
    pub market_id: i64,
    #[serde(rename = "ItemsUnlocked", default)]
    pub items_unlocked: Vec<BrokerUnlock>,
    #[serde(rename = "Commodities", default)]
    pub commodities: Vec<BrokerPaid>,
    #[serde(rename = "Materials", default)]
    pub materials: Vec<BrokerPaid>,
}

/// A module the purchase unlocked.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BrokerUnlock {
    #[serde(rename = "Name")]
    pub name: String,
}

/// A commodity or material paid.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct BrokerPaid {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Count")]
    pub count: i32,
    /// Materials only: `Raw`, `Manufactured`, `Encoded`.
    #[serde(rename = "Category", default)]
    pub category: Option<String>,
}

/// A commander exchanged materials at a material trader. The only event that says which
/// kind of trader a station has (`TraderType`: `raw`, `manufactured`, `encoded`); see
/// [`crate::material_trader::TraderType`]. What was paid and received is not kept.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MaterialTrade {
    #[serde(rename = "timestamp")]
    pub timestamp: String,
    #[serde(rename = "TraderType")]
    pub trader_type: String,
    #[serde(rename = "MarketID")]
    pub market_id: i64,
}

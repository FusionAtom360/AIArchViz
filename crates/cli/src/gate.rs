//! The T3 and T4 approval gate (spec 9.6, 10.4; Q-113 2 (a)). A stub: there
//! is no fetch or purchase tool yet (T-504), the allowlist starts empty, the
//! cap starts at zero and everything is held in memory for the host session.
//! Approving is not a tool: only the user's side calls it.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde_json::Value;

use crate::tools::Tier;

/// A purchase an agent asks for (10.4). Prices are in integer cents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purchase {
    pub price_cents: u64,
    pub seller: String,
    pub license: String,
}

/// Why the gate refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    DomainNotAllowed,
    DomainNotApproved,
    OverCap,
    UnknownPurchase,
    PurchaseNotApproved,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refusal::DomainNotAllowed => "the domain is not on the allowlist",
            Refusal::DomainNotApproved => "the user has not approved the domain",
            Refusal::OverCap => "the price is over the project's spending cap",
            Refusal::UnknownPurchase => "no such purchase",
            Refusal::PurchaseNotApproved => "the user has not approved the purchase",
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Approvals {
    allowlist: BTreeSet<String>,
    domains: BTreeSet<String>,
    cap_cents: u64,
    /// Purchases asked for, and whether the user approved each.
    purchases: BTreeMap<u32, (Purchase, bool)>,
}

impl Approvals {
    /// Puts a domain on the T3 allowlist.
    pub fn allow(&mut self, domain: &str) {
        self.allowlist.insert(domain.to_string());
    }

    /// The user's approval of a domain on the allowlist.
    pub fn approve_domain(&mut self, domain: &str) -> Result<(), Refusal> {
        if !self.allowlist.contains(domain) {
            return Err(Refusal::DomainNotAllowed);
        }
        self.domains.insert(domain.to_string());
        Ok(())
    }

    /// A fetch needs the domain both allowed and approved (9.6).
    pub fn check_fetch(&self, domain: &str) -> Result<(), Refusal> {
        if !self.allowlist.contains(domain) {
            Err(Refusal::DomainNotAllowed)
        } else if !self.domains.contains(domain) {
            Err(Refusal::DomainNotApproved)
        } else {
            Ok(())
        }
    }

    pub fn set_cap_cents(&mut self, cap: u64) {
        self.cap_cents = cap;
    }

    /// The total of the approved purchases.
    pub fn spent_cents(&self) -> u64 {
        self.purchases
            .values()
            .filter(|(_, approved)| *approved)
            .fold(0, |sum, (p, _)| sum.saturating_add(p.price_cents))
    }

    fn fits(&self, price: u64) -> Result<(), Refusal> {
        if price > self.cap_cents.saturating_sub(self.spent_cents()) {
            return Err(Refusal::OverCap);
        }
        Ok(())
    }

    /// Records a purchase for the user to approve; refused if it would not
    /// fit under the cap.
    pub fn request_purchase(&mut self, purchase: Purchase) -> Result<u32, Refusal> {
        self.fits(purchase.price_cents)?;
        let id = u32::try_from(self.purchases.len()).map_err(|_| Refusal::UnknownPurchase)?;
        self.purchases.insert(id, (purchase, false));
        Ok(id)
    }

    /// The user's approval of a purchase, checked against the cap again.
    pub fn approve_purchase(&mut self, id: u32) -> Result<(), Refusal> {
        let (purchase, approved) = self.purchases.get(&id).ok_or(Refusal::UnknownPurchase)?;
        if *approved {
            return Ok(());
        }
        self.fits(purchase.price_cents)?;
        if let Some(entry) = self.purchases.get_mut(&id) {
            entry.1 = true;
        }
        Ok(())
    }

    /// Whether the user approved this purchase.
    pub fn check_purchase(&self, id: u32) -> Result<(), Refusal> {
        match self.purchases.get(&id) {
            None => Err(Refusal::UnknownPurchase),
            Some((_, false)) => Err(Refusal::PurchaseNotApproved),
            Some((_, true)) => Ok(()),
        }
    }

    /// The check the tool dispatcher makes before a T3 or T4 call: a fetch
    /// names its `domain`, a purchase the `purchase_id` the user approved.
    pub(crate) fn gate(&self, tier: Tier, args: &Value) -> Result<(), Refusal> {
        match tier {
            Tier::T0 | Tier::T1 | Tier::T2 => Ok(()),
            Tier::T3 => {
                let domain = args.get("domain").and_then(Value::as_str);
                self.check_fetch(domain.ok_or(Refusal::DomainNotAllowed)?)
            }
            Tier::T4 => {
                let id = args
                    .get("purchase_id")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok());
                self.check_purchase(id.ok_or(Refusal::UnknownPurchase)?)
            }
        }
    }
}

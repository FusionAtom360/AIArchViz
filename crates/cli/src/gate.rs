//! The T3 and T4 approval gate (spec 9.6, 10.4; Q-113 2, Q-134). The
//! allowlist starts with the manufacturer domain of the G-9 machine and grows
//! only when the user adds a domain; a fetch needs its domain allowed and
//! approved by the user; a purchase is only ever a request until the user
//! approves it, and the cap (integer cents, 0 until the user sets it) limits
//! what may be asked for. Approving is not a tool: only the user's side calls
//! it. The host keeps what the user decided with the project (`acquire`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::Tier;

/// The domains on the allowlist before the user adds any (Q-134 answer).
pub const DEFAULT_ALLOWLIST: [&str; 1] = ["tormach.com"];

/// A purchase an agent asks for (10.4). Prices are in integer cents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Purchase {
    /// What it is, as the agent names it. Untrusted.
    pub name: String,
    pub price_cents: u64,
    pub seller: String,
    pub license: String,
    /// The seller's page, where the user checks out in their own browser.
    pub url: String,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approvals {
    allowlist: BTreeSet<String>,
    domains: BTreeSet<String>,
    /// Allowed domains an agent tried before the user approved them.
    requested: BTreeSet<String>,
    cap_cents: u64,
    /// Purchases asked for, and whether the user approved each.
    purchases: BTreeMap<u32, (Purchase, bool)>,
    /// The number the next request takes. A number is never reused.
    next_purchase: u32,
    /// The highest tier the built-in assistant is given. The user's choice.
    agent_tier: Tier,
}

impl Default for Approvals {
    fn default() -> Self {
        Approvals {
            allowlist: DEFAULT_ALLOWLIST.iter().map(ToString::to_string).collect(),
            domains: BTreeSet::new(),
            requested: BTreeSet::new(),
            cap_cents: 0,
            purchases: BTreeMap::new(),
            next_purchase: 0,
            agent_tier: Tier::T2,
        }
    }
}

fn tier_number(tier: Tier) -> u8 {
    match tier {
        Tier::T0 => 0,
        Tier::T1 => 1,
        Tier::T2 => 2,
        Tier::T3 => 3,
        Tier::T4 => 4,
    }
}

fn default_agent_tier() -> u8 {
    2
}

/// What of the approvals is kept with the project: the user's decisions only.
/// A request waits in memory, so an agent's asking never writes a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredApprovals {
    #[serde(default)]
    pub allowlist: BTreeSet<String>,
    #[serde(default)]
    pub approved_domains: BTreeSet<String>,
    #[serde(default)]
    pub cap_cents: u64,
    /// The purchases the user approved, oldest first.
    #[serde(default)]
    pub purchases: Vec<Purchase>,
    /// The highest tier number given to the built-in assistant, 2 to 4.
    #[serde(default = "default_agent_tier")]
    pub agent_tier: u8,
}

impl Default for StoredApprovals {
    fn default() -> Self {
        StoredApprovals {
            allowlist: BTreeSet::new(),
            approved_domains: BTreeSet::new(),
            cap_cents: 0,
            purchases: Vec::new(),
            agent_tier: default_agent_tier(),
        }
    }
}

impl Approvals {
    /// Puts a domain on the T3 allowlist. Only the user's side calls it.
    pub fn allow(&mut self, domain: &str) {
        self.allowlist.insert(domain.to_string());
    }

    /// Takes a domain's approval away, and takes it off the allowlist unless
    /// the program ships it there. Only the user's side calls it.
    pub fn disallow(&mut self, domain: &str) {
        self.domains.remove(domain);
        self.requested.remove(domain);
        if !DEFAULT_ALLOWLIST.contains(&domain) {
            self.allowlist.remove(domain);
        }
    }

    /// The user's approval of a domain on the allowlist.
    pub fn approve_domain(&mut self, domain: &str) -> Result<(), Refusal> {
        if !self.allowlist.contains(domain) {
            return Err(Refusal::DomainNotAllowed);
        }
        self.domains.insert(domain.to_string());
        self.requested.remove(domain);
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

    /// Notes that an agent tried an allowed domain the user has not approved,
    /// so the app can offer it. Anything else is not noted.
    pub(crate) fn note_request(&mut self, domain: &str) {
        if self.allowlist.contains(domain) && !self.domains.contains(domain) {
            self.requested.insert(domain.to_string());
        }
    }

    /// The allowed domains an agent has tried and the user has not approved.
    pub fn requested_domains(&self) -> Vec<&str> {
        self.requested.iter().map(String::as_str).collect()
    }

    /// Every domain on the allowlist.
    pub fn allowed_domains(&self) -> Vec<&str> {
        self.allowlist.iter().map(String::as_str).collect()
    }

    /// The allowed domains the user approved.
    pub fn approved_domains(&self) -> Vec<&str> {
        self.domains.iter().map(String::as_str).collect()
    }

    pub fn set_cap_cents(&mut self, cap: u64) {
        self.cap_cents = cap;
    }

    pub fn cap_cents(&self) -> u64 {
        self.cap_cents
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
        let id = self.next_purchase;
        self.next_purchase = id.checked_add(1).ok_or(Refusal::UnknownPurchase)?;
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

    /// The user's refusal of a purchase that is still waiting.
    pub fn decline_purchase(&mut self, id: u32) -> Result<(), Refusal> {
        match self.purchases.get(&id) {
            None => Err(Refusal::UnknownPurchase),
            Some((_, true)) => Err(Refusal::UnknownPurchase),
            Some((_, false)) => {
                self.purchases.remove(&id);
                Ok(())
            }
        }
    }

    /// A purchase, and whether the user approved it.
    pub fn purchase(&self, id: u32) -> Option<(&Purchase, bool)> {
        self.purchases.get(&id).map(|(p, a)| (p, *a))
    }

    /// The purchases still waiting for the user, by number.
    pub fn waiting_purchases(&self) -> Vec<(u32, &Purchase)> {
        self.purchases
            .iter()
            .filter(|(_, (_, approved))| !approved)
            .map(|(id, (p, _))| (*id, p))
            .collect()
    }

    /// Whether the user approved this purchase.
    pub fn check_purchase(&self, id: u32) -> Result<(), Refusal> {
        match self.purchases.get(&id) {
            None => Err(Refusal::UnknownPurchase),
            Some((_, false)) => Err(Refusal::PurchaseNotApproved),
            Some((_, true)) => Ok(()),
        }
    }

    /// The decisions to keep with the project.
    pub fn to_stored(&self) -> StoredApprovals {
        StoredApprovals {
            allowlist: self.allowlist.clone(),
            approved_domains: self.domains.clone(),
            cap_cents: self.cap_cents,
            purchases: self
                .purchases
                .values()
                .filter(|(_, approved)| *approved)
                .map(|(p, _)| p.clone())
                .collect(),
            agent_tier: tier_number(self.agent_tier),
        }
    }

    /// The highest tier the built-in assistant is given (T2 until the user
    /// raises it).
    pub fn agent_tier(&self) -> Tier {
        self.agent_tier
    }

    /// Sets it. Only the user's side calls this. T2 to T4 only: less than T2
    /// would take away the tools the assistant has.
    pub fn set_agent_tier(&mut self, tier: Tier) -> bool {
        let ok = matches!(tier, Tier::T2 | Tier::T3 | Tier::T4);
        if ok {
            self.agent_tier = tier;
        }
        ok
    }

    /// The approvals a project's kept decisions give. A stored approval of a
    /// domain that is not on the list is dropped, and so is a purchase that
    /// no longer fits the cap, so a hand-edited file cannot approve more
    /// than the user could.
    pub fn from_stored(stored: StoredApprovals) -> Self {
        let mut a = Approvals::default();
        a.allowlist.extend(stored.allowlist);
        a.domains = stored
            .approved_domains
            .into_iter()
            .filter(|d| a.allowlist.contains(d))
            .collect();
        a.cap_cents = stored.cap_cents;
        a.agent_tier = match stored.agent_tier {
            3 => Tier::T3,
            4 => Tier::T4,
            _ => Tier::T2,
        };
        for purchase in stored.purchases {
            let id = a.next_purchase;
            a.next_purchase = id.saturating_add(1);
            a.purchases.insert(id, (purchase, true));
        }
        a
    }

    /// The check the tool dispatcher makes before a T3 or T4 call: a fetch
    /// names its `domain`. `request_purchase` is a request, so it passes the
    /// gate and is checked against the cap when it is recorded; the user's
    /// approval comes after, outside any tool.
    pub(crate) fn gate(&self, tier: Tier, name: &str, args: &Value) -> Result<(), Refusal> {
        match tier {
            Tier::T0 | Tier::T1 | Tier::T2 => Ok(()),
            Tier::T3 => {
                let domain = args.get("domain").and_then(Value::as_str);
                self.check_fetch(domain.ok_or(Refusal::DomainNotAllowed)?)
            }
            Tier::T4 if name == "request_purchase" => Ok(()),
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

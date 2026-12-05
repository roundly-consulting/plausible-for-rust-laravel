use std::fmt;

use money_for_rust_laravel::{Amount, Money, MoneyError};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::PlausibleError;

/// The revenue of a goal conversion, sent with an event as `{"currency": "EUR", "amount":
/// "12.99"}`: an amount of an ISO 4217 currency, in the currency's own minor-unit precision
/// (`1.5 BHD` is sent as `1.500`).
#[derive(Debug, Clone, PartialEq)]
pub struct Revenue {
    amount: Money,
}

impl Revenue {
    /// Revenue of `amount`.
    ///
    /// # Errors
    ///
    /// [`PlausibleError::InvalidRevenueCurrency`] when the currency isn't ISO 4217 (Plausible
    /// knows no custom currencies).
    pub fn new(amount: Money) -> Result<Self, PlausibleError> {
        if !amount.currency().is_iso() {
            return Err(PlausibleError::InvalidRevenueCurrency {
                currency: amount.currency().code().to_owned(),
            });
        }
        Ok(Self { amount })
    }

    /// Revenue of `amount` (`"12.99"`, `1000`) in `currency` (`"EUR"`, any letter case).
    ///
    /// # Errors
    ///
    /// [`PlausibleError::InvalidRevenueCurrency`] for an unknown, malformed or custom currency,
    /// and [`PlausibleError::InvalidRevenueAmount`] for an amount money can't read or that is
    /// more precise than the currency.
    pub fn of<A>(amount: A, currency: &str) -> Result<Self, PlausibleError>
    where
        A: Into<Amount> + fmt::Display,
    {
        let input = amount.to_string();
        match Money::of_major(amount, currency) {
            Ok(money) => Self::new(money),
            Err(MoneyError::UnknownCurrency { .. } | MoneyError::InvalidCurrency(_)) => {
                Err(PlausibleError::InvalidRevenueCurrency {
                    currency: currency.to_owned(),
                })
            }
            Err(error) => Err(PlausibleError::InvalidRevenueAmount {
                input,
                reason: error.to_string(),
            }),
        }
    }

    /// The amount.
    pub fn amount(&self) -> &Money {
        &self.amount
    }

    /// The ISO 4217 code, as sent.
    pub fn currency(&self) -> &str {
        self.amount.currency().code()
    }

    /// The decimal amount, as sent (`"12.99"`).
    pub fn decimal(&self) -> String {
        self.amount.to_decimal()
    }
}

#[derive(Serialize, Deserialize)]
struct Wire {
    currency: String,
    amount: String,
}

impl Serialize for Revenue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Wire {
            currency: self.currency().to_owned(),
            amount: self.decimal(),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Revenue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        Self::of(wire.amount.as_str(), &wire.currency).map_err(serde::de::Error::custom)
    }
}

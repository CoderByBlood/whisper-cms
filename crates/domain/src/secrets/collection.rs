//! An instance's set of secrets.

use std::collections::BTreeMap;

use jiff::Timestamp;

use super::{SecretName, SecretValue};
use crate::configuration::{EnvironmentName, InvalidValue};

/// What listing shows of a secret: never its value (FR-011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecretRecord {
    /// The environment the secret belongs to.
    pub environment: EnvironmentName,
    /// The secret's name.
    pub name: SecretName,
    /// When its value was last set.
    pub changed: Timestamp,
}

/// One stored value and when it was set.
#[derive(Debug)]
struct Entry {
    value: SecretValue,
    changed: Timestamp,
}

/// An instance's secrets: at most one value per environment and name, and at most
/// [`Secrets::MAX`] of them. Reads never fall back to another environment (FR-009).
#[derive(Debug, Default)]
pub struct Secrets(BTreeMap<(SecretName, EnvironmentName), Entry>);

impl Secrets {
    /// The most secrets a set may hold.
    pub const MAX: usize = 1024;

    /// The value of `name` in `environment`, if it is stored.
    #[must_use]
    pub fn get(&self, environment: &EnvironmentName, name: &SecretName) -> Option<&SecretValue> {
        self.0
            .get(&(name.clone(), environment.clone()))
            .map(|entry| &entry.value)
    }

    /// Stores `value` as `name` in `environment`, set at `now`, replacing any value it had.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] when the set is full and `name` is new in `environment`.
    pub fn set(
        &mut self,
        environment: EnvironmentName,
        name: SecretName,
        value: SecretValue,
        now: Timestamp,
    ) -> Result<(), InvalidValue> {
        let key = (name, environment);
        if self.0.len() >= Self::MAX && !self.0.contains_key(&key) {
            return Err(InvalidValue::TooMany { max: Self::MAX });
        }
        self.0.insert(
            key,
            Entry {
                value,
                changed: now,
            },
        );
        Ok(())
    }

    /// Removes `name` from `environment`; whether it was stored.
    pub fn remove(&mut self, environment: &EnvironmentName, name: &SecretName) -> bool {
        self.0
            .remove(&(name.clone(), environment.clone()))
            .is_some()
    }

    /// Takes the value of `name` in `environment` out of the set, if it is stored; the rest of the
    /// set is dropped and wiped.
    #[must_use]
    pub fn take(mut self, environment: &EnvironmentName, name: &SecretName) -> Option<SecretValue> {
        self.0
            .remove(&(name.clone(), environment.clone()))
            .map(|entry| entry.value)
    }

    /// What listing shows of every secret, sorted by name, then environment.
    #[must_use]
    pub fn records(&self) -> Vec<SecretRecord> {
        self.entries().map(|(record, _)| record).collect()
    }

    /// Every secret with its value, sorted by name, then environment; for sealing the store.
    pub fn entries(&self) -> impl Iterator<Item = (SecretRecord, &SecretValue)> {
        self.0.iter().map(|((name, environment), entry)| {
            (
                SecretRecord {
                    environment: environment.clone(),
                    name: name.clone(),
                    changed: entry.changed,
                },
                &entry.value,
            )
        })
    }

    /// How many secrets the set holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the set holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

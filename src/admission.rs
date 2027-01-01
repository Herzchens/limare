//! Shared processing budget in cost units.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug)]
struct Inner {
    capacity: u32,
    used: AtomicU32,
}

/// A budget shared by all processors of the host. Cloning shares the budget.
#[derive(Clone, Debug)]
pub struct Budget {
    inner: Arc<Inner>,
}

/// The request does not fit. Nothing was reserved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionError {
    /// Units asked for.
    pub requested: u32,
    /// Units that are free.
    pub available: u32,
}

impl fmt::Display for AdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "not enough DSP capacity: requested {} units, {} available",
            self.requested, self.available
        )
    }
}

impl std::error::Error for AdmissionError {}

/// Units held until dropped.
#[derive(Debug)]
pub struct Reservation {
    inner: Arc<Inner>,
    units: u32,
}

impl Budget {
    /// A budget of `capacity` units.
    pub fn new(capacity: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                capacity,
                used: AtomicU32::new(0),
            }),
        }
    }

    /// Units in total.
    pub fn capacity(&self) -> u32 {
        self.inner.capacity
    }

    /// Units reserved now.
    pub fn used(&self) -> u32 {
        self.inner.used.load(Ordering::Acquire)
    }

    /// Reserves `units`, or nothing when they do not fit.
    pub fn try_reserve(&self, units: u32) -> Result<Reservation, AdmissionError> {
        let mut reservation = Reservation {
            inner: Arc::clone(&self.inner),
            units: 0,
        };
        reservation.resize(units)?;
        Ok(reservation)
    }
}

impl Reservation {
    /// Units held.
    pub fn units(&self) -> u32 {
        self.units
    }

    /// Atomically changes the held amount. On failure the old amount is kept.
    /// Shrinking always succeeds.
    pub fn resize(&mut self, units: u32) -> Result<(), AdmissionError> {
        if units <= self.units {
            self.inner
                .used
                .fetch_sub(self.units - units, Ordering::AcqRel);
        } else {
            let extra = units - self.units;
            self.inner
                .used
                .try_update(Ordering::AcqRel, Ordering::Acquire, |used| {
                    used.checked_add(extra)
                        .filter(|&total| total <= self.inner.capacity)
                })
                .map_err(|used| AdmissionError {
                    requested: extra,
                    available: self.inner.capacity.saturating_sub(used),
                })?;
        }
        self.units = units;
        Ok(())
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        self.inner.used.fetch_sub(self.units, Ordering::AcqRel);
    }
}

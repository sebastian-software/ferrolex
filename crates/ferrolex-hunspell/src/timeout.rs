// Licensed to the Apache Software Foundation (ASF) under one or more
// contributor license agreements. See the NOTICE file distributed with
// this work for additional information regarding copyright ownership.
// The ASF licenses this file to You under the Apache License, Version 2.0
// (the "License"); you may not use this file except in compliance with
// the License. You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.
//
// Modified by Sebastian Software GmbH: translated from Java to Rust from
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/TimeoutPolicy.java and
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/SuggestionTimeoutException.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Time limits for suggestions.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// The time is only checked once in so many calls.
const CALLS_PER_CHECK: u32 = 100;

/// A computation was stopped because it took too long.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Stopped;

/// Stops a computation after a deadline.
pub(crate) struct TimeLimit {
    deadline: Option<Instant>,
    remaining_calls: Cell<u32>,
}

impl TimeLimit {
    pub(crate) fn new(limit: Option<Duration>) -> Self {
        Self {
            // A limit beyond the range of the clock is no limit.
            deadline: limit.and_then(|limit| Instant::now().checked_add(limit)),
            remaining_calls: Cell::new(CALLS_PER_CHECK),
        }
    }

    /// A limit that is reached at the given number of calls.
    #[cfg(test)]
    pub(crate) fn after_calls(calls: u32) -> Self {
        Self {
            remaining_calls: Cell::new(calls),
            ..Self::new(Some(Duration::ZERO))
        }
    }

    /// Has to be called regularly during long computations.
    pub(crate) fn check(&self) -> Result<(), Stopped> {
        let Some(deadline) = self.deadline else {
            return Ok(());
        };
        let remaining = self.remaining_calls.get() - 1;
        if remaining > 0 {
            self.remaining_calls.set(remaining);
            return Ok(());
        }
        self.remaining_calls.set(CALLS_PER_CHECK);
        if Instant::now() > deadline {
            return Err(Stopped);
        }
        Ok(())
    }
}

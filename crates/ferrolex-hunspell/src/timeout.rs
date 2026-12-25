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

/// How much work is done before the clock is read, because reading it takes time. One
/// unit of work is about what it takes to compare two characters.
const WORK_PER_CHECK: usize = 10_000;

/// A computation was stopped because it took too long.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Stopped;

/// The result of a computation that a time limit can stop.
pub(crate) type Checked<T> = Result<T, Stopped>;

/// Notes that some work will be done if there is a limit, see [`TimeLimit::spend`].
pub(crate) fn spend(limit: Option<&TimeLimit>, work: usize) -> Checked<()> {
    limit.map_or(Ok(()), |limit| limit.spend(work))
}

/// Stops a computation after a deadline.
pub(crate) struct TimeLimit {
    deadline: Option<Instant>,
    /// Stays at 0 after the deadline.
    work_before_check: Cell<usize>,
}

impl TimeLimit {
    pub(crate) fn new(limit: Option<Duration>) -> Self {
        Self {
            // A limit beyond the range of the clock is no limit.
            deadline: limit.and_then(|limit| Instant::now().checked_add(limit)),
            work_before_check: Cell::new(WORK_PER_CHECK),
        }
    }

    /// A limit that is reached after the given amount of work, no matter how long it takes.
    pub(crate) fn after_work(work: usize) -> Self {
        Self {
            work_before_check: Cell::new(work),
            ..Self::new(Some(Duration::ZERO))
        }
    }

    /// Has to be called regularly during long computations, before the given amount of
    /// work.
    pub(crate) fn spend(&self, work: usize) -> Checked<()> {
        let Some(deadline) = self.deadline else {
            return Ok(());
        };
        let left = self.work_before_check.get();
        if work < left {
            self.work_before_check.set(left - work);
            return Ok(());
        }
        if Instant::now() >= deadline {
            self.work_before_check.set(0);
            return Err(Stopped);
        }
        self.work_before_check.set(WORK_PER_CHECK);
        Ok(())
    }
}

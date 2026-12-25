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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/FlagEnumerator.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! Deduplicated storage of flag sets.

use rustc_hash::FxHashMap;

use crate::flags::{FLAG_UNSET, Flag};

/// Gives every distinct sorted flag sequence an id and stores the sequences in
/// one array.
pub(crate) struct FlagEnumerator {
    data: Vec<u16>,
    indices: FxHashMap<Box<[Flag]>, u32>,
}

impl FlagEnumerator {
    pub(crate) fn new() -> Self {
        let mut enumerator = Self {
            data: Vec::new(),
            indices: FxHashMap::default(),
        };
        // No flags have the id 0.
        enumerator.insert(Vec::new(), 0);
        enumerator
    }

    pub(crate) fn add(&mut self, mut flags: Vec<Flag>) -> Result<u32, String> {
        flags.sort_unstable();
        if let Some(&existing) = self.indices.get(flags.as_slice()) {
            return Ok(existing);
        }
        let length = u16::try_from(flags.len()).map_err(|_| "Too many flags".to_owned())?;
        Ok(self.insert(flags, length))
    }

    fn insert(&mut self, flags: Vec<Flag>, length: u16) -> u32 {
        let id = u32::try_from(self.data.len()).expect("flag data is smaller than the dictionary");
        self.data.push(length);
        self.data.extend_from_slice(&flags);
        self.indices.insert(flags.into_boxed_slice(), id);
        id
    }

    pub(crate) fn finish(self) -> FlagLookup {
        FlagLookup {
            data: self.data.into_boxed_slice(),
        }
    }
}

/// Answers which flags a flag set contains.
#[derive(Debug)]
pub(crate) struct FlagLookup {
    data: Box<[u16]>,
}

impl FlagLookup {
    pub(crate) fn has_flag(&self, id: u32, flag: Flag) -> bool {
        has_flag_in_sorted(flag, self.flags(id))
    }

    /// The sorted flags of a flag set.
    pub(crate) fn flags(&self, id: u32) -> &[Flag] {
        let start = id as usize;
        let length = usize::from(self.data[start]);
        &self.data[start + 1..=start + length]
    }
}

pub(crate) fn has_flag_in_sorted(flag: Flag, sorted: &[Flag]) -> bool {
    flag != FLAG_UNSET
        && sorted
            .iter()
            .take_while(|&&candidate| candidate <= flag)
            .any(|&candidate| candidate == flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_flag_sets_in_any_order() {
        let mut enumerator = FlagEnumerator::new();
        assert_eq!(enumerator.add(Vec::new()), Ok(0));
        let first = enumerator.add(vec![3, 1]).unwrap();
        assert_eq!(enumerator.add(vec![1, 3]), Ok(first));
        let second = enumerator.add(vec![2]).unwrap();
        let lookup = enumerator.finish();

        assert_eq!(lookup.flags(first), [1, 3]);
        assert!(lookup.has_flag(first, 3));
        assert!(!lookup.has_flag(first, 2));
        assert!(lookup.has_flag(second, 2));
        assert!(!lookup.has_flag(0, FLAG_UNSET));
    }
}

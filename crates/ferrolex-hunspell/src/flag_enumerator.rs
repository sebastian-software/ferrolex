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

use crate::flags::Flag;

/// The position of a flag set in a [`FlagLookup`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(crate) struct FlagSetId(pub(crate) u32);

impl FlagSetId {
    /// The set without any flags.
    pub(crate) const EMPTY: Self = Self(0);
}

/// Gives every distinct sorted flag sequence an id and stores the sequences in
/// one array.
pub(crate) struct FlagEnumerator {
    data: Vec<u16>,
    indices: FxHashMap<Box<[Flag]>, FlagSetId>,
}

impl FlagEnumerator {
    pub(crate) fn new() -> Self {
        let mut enumerator = Self {
            data: Vec::new(),
            indices: FxHashMap::default(),
        };
        let empty = enumerator.insert(Vec::new(), 0);
        debug_assert_eq!(empty, FlagSetId::EMPTY);
        enumerator
    }

    pub(crate) fn add(&mut self, mut flags: Vec<Flag>) -> Result<FlagSetId, String> {
        flags.sort_unstable();
        if let Some(&existing) = self.indices.get(flags.as_slice()) {
            return Ok(existing);
        }
        let length = u16::try_from(flags.len()).map_err(|_| "Too many flags".to_owned())?;
        Ok(self.insert(flags, length))
    }

    fn insert(&mut self, flags: Vec<Flag>, length: u16) -> FlagSetId {
        let id = u32::try_from(self.data.len()).expect("flag data is smaller than the dictionary");
        self.data.push(length);
        self.data.extend_from_slice(&flags);
        self.indices.insert(flags.into_boxed_slice(), FlagSetId(id));
        FlagSetId(id)
    }

    pub(crate) fn finish(self) -> FlagLookup {
        FlagLookup {
            data: self.data.into_boxed_slice(),
        }
    }
}

/// In small sets, a linear search is faster than a binary one.
const MAX_LINEAR_SEARCH: usize = 32;

#[cold]
fn find_in_large_set(flags: &[Flag], flag: Flag) -> bool {
    flag != 0 && flags.binary_search(&flag).is_ok()
}

/// Answers which flags a flag set contains.
#[derive(Debug)]
pub(crate) struct FlagLookup {
    data: Box<[u16]>,
}

impl FlagLookup {
    /// Whether a flag set contains a flag. Lucene never finds the flag 0.
    pub(crate) fn has_flag(&self, id: FlagSetId, flag: Flag) -> bool {
        let flags = self.flags(id);
        if flags.len() > MAX_LINEAR_SEARCH {
            return find_in_large_set(flags, flag);
        }
        flag != 0
            && flags
                .iter()
                .take_while(|&&candidate| candidate <= flag)
                .any(|&candidate| candidate == flag)
    }

    /// The sorted flags of a flag set.
    pub(crate) fn flags(&self, id: FlagSetId) -> &[Flag] {
        let start = id.0 as usize;
        let length = usize::from(self.data[start]);
        &self.data[start + 1..=start + length]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_flag_sets_in_any_order() {
        let mut enumerator = FlagEnumerator::new();
        assert_eq!(enumerator.add(Vec::new()), Ok(FlagSetId::EMPTY));
        let first = enumerator.add(vec![3, 1]).unwrap();
        assert_eq!(enumerator.add(vec![1, 3]), Ok(first));
        let second = enumerator.add(vec![2, 0]).unwrap();
        let lookup = enumerator.finish();

        assert_eq!(lookup.flags(first), [1, 3]);
        assert!(lookup.has_flag(first, 3));
        assert!(!lookup.has_flag(first, 2));
        assert!(lookup.has_flag(second, 2));
        assert!(!lookup.has_flag(second, 0));
    }
}

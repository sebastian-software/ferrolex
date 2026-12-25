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
// lucene/analysis/common/src/java/org/apache/lucene/analysis/hunspell/WordContext.java
// at commit e9bf7d4ff571ccd9271c8c7d24943418f5c2ad52 (Lucene 10.6.1).

//! The place of a root within a word.

use crate::dictionary::Dictionary;
use crate::flags::Flag;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WordContext {
    /// Not a compound.
    SimpleWord,
    /// The first root in a word with COMPOUNDFLAG/BEGIN/MIDDLE/END compounding.
    CompoundBegin,
    /// A middle root in a word with COMPOUNDFLAG/BEGIN/MIDDLE/END compounding.
    CompoundMiddle,
    /// The final root in a word with COMPOUNDFLAG/BEGIN/MIDDLE/END compounding.
    CompoundEnd,
    /// The final root in a word with COMPOUNDRULE compounding. Unlike
    /// [`Self::CompoundEnd`], it does not require COMPOUNDFLAG or COMPOUNDEND
    /// flags, but allows ONLYINCOMPOUND.
    CompoundRuleEnd,
}

impl WordContext {
    pub(crate) fn is_compound(self) -> bool {
        self != Self::SimpleWord
    }

    pub(crate) fn is_affix_allowed_without_special_permit(self, is_prefix: bool) -> bool {
        if is_prefix {
            self == Self::CompoundBegin
        } else {
            matches!(self, Self::CompoundEnd | Self::CompoundRuleEnd)
        }
    }

    pub(crate) fn required_flag(self, dictionary: &Dictionary) -> Option<Flag> {
        match self {
            Self::CompoundBegin => dictionary.directives.compound_begin,
            Self::CompoundMiddle => dictionary.directives.compound_middle,
            Self::CompoundEnd => dictionary.directives.compound_end,
            Self::CompoundRuleEnd | Self::SimpleWord => None,
        }
    }
}

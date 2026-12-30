//! Lookup of affixes by their text.

use std::collections::BTreeMap;

use crate::dictionary::{Affix, AffixId, StripId};
use crate::flags::{SpecialFlag, SpecialFlags};

/// Maps affix texts to affix ids. Lucene uses a finite-state transducer for this.
#[derive(Debug, Default)]
pub(crate) struct AffixTrie {
    /// Every node's edges are a sorted range of `labels` and `targets`.
    nodes: Vec<Node>,
    labels: Vec<char>,
    targets: Vec<u32>,
    affixes: Vec<AffixId>,
    strips: Vec<StripId>,
    total_text_length: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct Node {
    first_edge: u32,
    edge_count: u32,
    first_affix: u32,
    affix_count: u32,
    first_strip: u32,
    strip_count: u32,
    special_flags: SpecialFlags,
    /// The special flags that any affix from here on has.
    later_special_flags: SpecialFlags,
    has_second_stage: bool,
}

/// All affixes with the same text, and what is known about them together.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AffixGroup<'t> {
    pub(crate) affixes: &'t [AffixId],
    /// The distinct strip texts.
    pub(crate) strips: &'t [StripId],
    /// The special flags that any of the affixes has.
    pub(crate) special_flags: SpecialFlags,
    /// Whether any of the affixes has a second stage.
    pub(crate) has_second_stage: bool,
}

/// A position in the trie.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AffixNode(u32);

impl AffixNode {
    pub(crate) const ROOT: Self = Self(0);
}

impl AffixTrie {
    pub(crate) fn new(entries: &BTreeMap<Vec<char>, Vec<AffixId>>) -> Self {
        let mut trie = Self {
            total_text_length: entries.keys().map(Vec::len).sum(),
            ..Self::default()
        };
        let sorted: Vec<(&[char], &[AffixId])> = entries
            .iter()
            .map(|(text, affixes)| (text.as_slice(), affixes.as_slice()))
            .collect();
        trie.nodes.push(Node::default());
        // Breadth first, so that the edges of a node are adjacent.
        let mut pending = std::collections::VecDeque::from([(0, 0, &sorted[..])]);
        while let Some((node, depth, mut entries)) = pending.pop_front() {
            let first_affix = to_u32(trie.affixes.len());
            if let Some(((_, affixes), rest)) = entries
                .split_first()
                .filter(|((text, _), _)| text.len() == depth)
            {
                trie.affixes.extend_from_slice(affixes);
                entries = rest;
            }
            let first_edge = to_u32(trie.labels.len());
            for children in entries.chunk_by(|a, b| a.0[depth] == b.0[depth]) {
                let target = trie.nodes.len();
                trie.nodes.push(Node::default());
                trie.labels.push(children[0].0[depth]);
                trie.targets.push(to_u32(target));
                pending.push_back((target, depth + 1, children));
            }
            trie.nodes[node] = Node {
                first_edge,
                edge_count: to_u32(trie.labels.len()) - first_edge,
                first_affix,
                affix_count: to_u32(trie.affixes.len()) - first_affix,
                ..Node::default()
            };
        }
        trie
    }

    /// Collects what the affixes with the same text have in common.
    pub(crate) fn summarize_affixes(&mut self, affixes: &[Affix]) {
        self.strips.clear();
        for node in &mut self.nodes {
            let first_strip = self.strips.len();
            node.special_flags = SpecialFlags::default();
            node.has_second_stage = false;
            let start = node.first_affix as usize;
            for &affix in &self.affixes[start..start + node.affix_count as usize] {
                let affix = &affixes[affix.0 as usize];
                node.special_flags = node.special_flags.union(affix.special_flags);
                node.has_second_stage |= affix.has_second_stage;
                if !self.strips[first_strip..].contains(&affix.strip) {
                    self.strips.push(affix.strip);
                }
            }
            node.first_strip = to_u32(first_strip);
            node.strip_count = to_u32(self.strips.len()) - node.first_strip;
        }
        // The targets of a node come after it.
        for index in (0..self.nodes.len()).rev() {
            let node = self.nodes[index];
            let edges = node.first_edge as usize..(node.first_edge + node.edge_count) as usize;
            self.nodes[index].later_special_flags = self.targets[edges]
                .iter()
                .map(|&target| self.nodes[target as usize].later_special_flags)
                .fold(node.special_flags, SpecialFlags::union);
        }
    }

    /// How many characters all affix texts have together.
    pub(crate) fn total_text_length(&self) -> usize {
        self.total_text_length
    }

    /// The node after reading one more character.
    pub(crate) fn next(&self, node: AffixNode, c: char) -> Option<AffixNode> {
        let node = self.nodes.get(node.0 as usize)?;
        let edges = node.first_edge as usize..(node.first_edge + node.edge_count) as usize;
        let edge = self.labels[edges.clone()].binary_search(&c).ok()?;
        Some(AffixNode(self.targets[edges.start + edge]))
    }

    /// The characters that can follow after the node.
    pub(crate) fn next_chars(&self, node: AffixNode) -> &[char] {
        self.nodes.get(node.0 as usize).map_or(&[], |node| {
            &self.labels[node.first_edge as usize..(node.first_edge + node.edge_count) as usize]
        })
    }

    /// Whether there is an affix with the flag at this node or after it.
    pub(crate) fn leads_to(&self, node: AffixNode, flag: SpecialFlag) -> bool {
        self.nodes
            .get(node.0 as usize)
            .is_some_and(|node| node.later_special_flags.contains(flag))
    }

    /// The affixes whose text ends at this node, with their summary.
    pub(crate) fn group(&self, node: AffixNode) -> Option<AffixGroup<'_>> {
        let affixes = self.affixes(node);
        if affixes.is_empty() {
            return None;
        }
        let node = &self.nodes[node.0 as usize];
        let start = node.first_strip as usize;
        Some(AffixGroup {
            affixes,
            strips: &self.strips[start..start + node.strip_count as usize],
            special_flags: node.special_flags,
            has_second_stage: node.has_second_stage,
        })
    }

    /// The affixes whose text ends at this node.
    pub(crate) fn affixes(&self, node: AffixNode) -> &[AffixId] {
        self.nodes.get(node.0 as usize).map_or(&[], |node| {
            let start = node.first_affix as usize;
            &self.affixes[start..start + node.affix_count as usize]
        })
    }

    /// Visits all texts in ascending order together with their affixes.
    pub(crate) fn for_each(&self, mut visit: impl FnMut(&[char], &[AffixId])) {
        let mut text = Vec::new();
        // Pairs of a node and the length of the text that leads to its parent.
        let mut pending = vec![(AffixNode::ROOT, 0, None)];
        while let Some((node, parent_length, label)) = pending.pop() {
            text.truncate(parent_length);
            text.extend(label);
            let affixes = self.affixes(node);
            if !affixes.is_empty() {
                visit(&text, affixes);
            }
            let Some(node) = self.nodes.get(node.0 as usize) else {
                return;
            };
            for edge in (node.first_edge..node.first_edge + node.edge_count).rev() {
                let edge = edge as usize;
                let target = AffixNode(self.targets[edge]);
                pending.push((target, text.len(), Some(self.labels[edge])));
            }
        }
    }
}

fn to_u32(value: usize) -> u32 {
    u32::try_from(value).expect("affix data is smaller than the affix file")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> BTreeMap<Vec<char>, Vec<AffixId>> {
        [
            ("", vec![7]),
            ("s", vec![1, 4]),
            ("se", vec![2]),
            ("xy", vec![3]),
        ]
        .into_iter()
        .map(|(text, affixes)| {
            (
                text.chars().collect(),
                affixes.into_iter().map(AffixId).collect(),
            )
        })
        .collect()
    }

    fn lookup<'t>(trie: &'t AffixTrie, text: &str) -> Option<&'t [AffixId]> {
        let mut node = AffixNode::ROOT;
        for c in text.chars() {
            node = trie.next(node, c)?;
        }
        Some(trie.affixes(node))
    }

    #[test]
    fn finds_affixes_by_text() {
        let trie = AffixTrie::new(&sample());
        assert_eq!(lookup(&trie, ""), Some(&[AffixId(7)][..]));
        assert_eq!(lookup(&trie, "s"), Some(&[AffixId(1), AffixId(4)][..]));
        assert_eq!(lookup(&trie, "se"), Some(&[AffixId(2)][..]));
        assert_eq!(lookup(&trie, "x"), Some(&[][..]));
        assert_eq!(lookup(&trie, "q"), None);
    }

    #[test]
    fn enumerates_in_order() {
        let trie = AffixTrie::new(&sample());
        assert_eq!(trie.total_text_length(), 5);
        let mut visited = BTreeMap::new();
        let mut order = Vec::new();
        trie.for_each(|text, affixes| {
            order.push(text.iter().collect::<String>());
            visited.insert(text.to_vec(), affixes.to_vec());
        });
        assert_eq!(visited, sample());
        assert_eq!(order, ["", "s", "se", "xy"]);
    }

    #[test]
    fn an_empty_trie_has_no_affixes() {
        let trie = AffixTrie::new(&BTreeMap::new());
        assert_eq!(lookup(&trie, ""), Some(&[][..]));
        assert_eq!(lookup(&trie, "a"), None);
    }
}

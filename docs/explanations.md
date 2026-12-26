# Explanations

`HunspellDictionary::explain` says why a dictionary accepts or rejects a word. It gives
the same answer as `contains` but is slower.

```rust
use ferrolex_hunspell::{AcceptedPiece, Explanation, import};

let dictionary = import(b"SFX S Y 1\nSFX S 0 s .\n", b"1\nword/S\n")?;
let Explanation::Accepted(pieces) = dictionary.explain("words") else {
    panic!("the word is correct");
};
let [AcceptedPiece::Word(derivation)] = &pieces[..] else {
    panic!("there is one word");
};
assert_eq!(derivation.stem, "word");
assert_eq!(derivation.affixes[0].add, "s");
# Ok::<(), ferrolex_hunspell::ImportError>(())
```

An accepted word has one piece, unless it was split, for example at a hyphen. A piece is
a number, a word, or a compound. Words and the parts of compounds name the dictionary
entry and the affixes that lead from the entry to the word. A text without a word, such as
`.`, is accepted and has no pieces.

A rejected word has one of these reasons:

| Reason | Meaning |
| --- | --- |
| `Forbidden` | The dictionary marks the word as wrong |
| `OnlyInCompound` | The word is only allowed as part of a compound |
| `NeedsAffix` | The entry is not a word without an affix |
| `NotFound` | There is no such word, and it cannot be derived |

The types are `#[non_exhaustive]`, because later versions can add reasons and details.
There can be several ways to derive a word. The explanation shows the first one that was
found.

## Command line

```console
$ ferrolex explain --hunspell de_DE_frami.aff Haustürschlüssel
```

The command prints the status and then the parts of the word or the reason. It succeeds
for rejected words, too. Use `ferrolex check` if the exit status should tell whether the
word is correct.
